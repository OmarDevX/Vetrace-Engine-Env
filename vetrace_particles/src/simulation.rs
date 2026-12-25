use std::f32::consts::{FRAC_1_PI, FRAC_PI_2};

use glam::{Affine3A, Quat, Vec3, Vec3A, Vec3Swizzles};
use rayon::prelude::*;
use vetrace_core::GlobalTransform;
use vetrace_render::{BatchedParticle, TRAIL_POINTS};

use crate::random::{another, Random};
use crate::{EmitterShape, EmitterTrigger, ParticleCollision, ParticleEmitter, ParticleForm};

/// The live particles of an emitter. The plugin adds this next to every
/// [`ParticleEmitter`].
#[derive(Clone, Debug)]
pub struct Particles {
    /// A particle keeps its slot for life, and free slots are used again, so
    /// that the renderer can tell which particle is which.
    slots: Vec<Particle>,
    free: Vec<u32>,
    trails: Trails,
    random: Random,
    /// Whether it was emitting after the last step.
    emitting: bool,
    /// Whether it ever has.
    started: bool,
    /// Whether it stopped by itself, and how long nothing has been left of it.
    ended: bool,
    rested: f32,
    /// Seconds since it started emitting.
    time: f32,
    /// Seconds since it was created, which moves the swirling air along.
    clock: f32,
    /// The part of a particle that is still due.
    due: f32,
    previous_place: Option<GlobalTransform>,
    /// What happened to its particles in the last frame, for the emitters that
    /// they trigger.
    events: Vec<Event>,
}

#[derive(Clone, Copy, Debug)]
struct Particle {
    position: Vec3,
    velocity: Vec3,
    age: f32,
    /// Zero for a free slot.
    lifetime: f32,
    size: f32,
    angle: f32,
    spin: f32,
    /// From 0 to 1, for everything that it picks at random but does not store.
    random: f32,
    stuck: bool,
    /// The way out of the surface that it hit in the last step, or zero.
    contact: Vec3,
}

impl Particle {
    fn is_alive(&self) -> bool { self.lifetime > 0.0 }
}

/// Something that happened to a particle, in world space.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Event {
    /// The kind of emitter that reacts to it.
    pub(crate) trigger: EmitterTrigger,
    position: Vec3,
    velocity: Vec3,
    /// Its way in this frame.
    way: Vec3,
    /// The way out of the surface it hit, for collisions.
    normal: Vec3,
}

/// Where a particle hits a surface, in world space.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    pub(crate) point: Vec3,
    /// Points out of the surface.
    pub(crate) normal: Vec3,
}

/// Finds the first surface on the way from a point along a vector.
pub(crate) type Obstacles<'a> = dyn Fn(Vec3, Vec3) -> Option<Hit> + Sync + 'a;

/// What an emitter depends on besides its settings.
pub(crate) struct Surroundings<'a> {
    pub(crate) place: GlobalTransform,
    pub(crate) obstacles: Option<&'a Obstacles<'a>>,
    /// What happened to the particles that trigger it.
    pub(crate) events: &'a [Event],
    /// What its own particles trigger.
    pub(crate) listeners: &'a [EmitterTrigger],
}

/// Longest step that is still simulated in one go, in seconds.
const MAX_STEP: f32 = 1.0 / 30.0;
/// Most steps per frame. After a longer hitch, particles run in slow motion.
const MAX_STEPS: u32 = 8;
/// Most steps that a prewarmed effect starts with.
const MAX_PREWARM_STEPS: u32 = 600;
const PARTICLES_PER_TASK: usize = 1024;
/// Particles that touch a surface more slowly than this only slide along it.
const IMPACT_SPEED: f32 = 0.5;

/// The coordinates that an emitter's particles are kept in: the world's, or
/// those of its entity.
struct Space {
    to_world: Affine3A,
    from_world: Affine3A,
    /// How much larger the effect is than its settings say.
    scale: f32,
}

impl Space {
    fn new(emitter: &ParticleEmitter, place: &GlobalTransform) -> Self {
        if !emitter.local_space {
            return Self { to_world: Affine3A::IDENTITY, from_world: Affine3A::IDENTITY, scale: mean_scale(place.scale) };
        }
        let to_world = Affine3A::from_scale_rotation_translation(place.scale, place.rotation, place.translation);
        Self { to_world, from_world: to_world.inverse(), scale: 1.0 }
    }
}

impl Particles {
    pub(crate) fn new(seed: u64) -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            trails: Trails::default(),
            random: Random::new(seed),
            emitting: false,
            started: false,
            ended: false,
            rested: 0.0,
            time: 0.0,
            clock: 0.0,
            due: 0.0,
            previous_place: None,
            events: Vec::new(),
        }
    }

    /// How many particles are alive.
    pub fn count(&self) -> usize { self.slots.len() - self.free.len() }

    /// Whether the effect ran and nothing of it is left or still to come.
    pub(crate) fn is_done(&self, emitter: &ParticleEmitter) -> bool {
        let over = match emitter.trigger {
            EmitterTrigger::Timed => self.started && !emitter.emitting,
            // Nothing comes without its parent.
            _ => true,
        };
        over && self.count() == 0
    }

    /// Starts an effect again `rest` seconds after it ended, for an emitter that
    /// is not told that it did.
    pub(crate) fn repeat(&mut self, emitter: &mut ParticleEmitter, dt: f32, rest: f32) {
        if !self.ended || !emitter.emitting { return; }
        emitter.emitting = false;
        if self.count() > 0 { return; }
        self.rested += dt;
        if self.rested >= rest {
            self.rested = 0.0;
            emitter.emitting = true;
        }
    }

    pub(crate) fn events(&self, trigger: EmitterTrigger) -> impl Iterator<Item = Event> + '_ {
        self.events.iter().copied().filter(move |event| event.trigger == trigger)
    }

    /// Advances by `dt` seconds. Returns whether anything may look different.
    pub(crate) fn advance(&mut self, emitter: &mut ParticleEmitter, around: &Surroundings<'_>, dt: f32) -> bool {
        self.events.clear();
        let dt = dt * emitter.time_scale;
        // Paused, or a frame of a loop that keeps its own time.
        if !(dt > 0.0 && dt.is_finite()) { return false; }
        let before = self.count();
        let to = around.place.clone();
        let from = self.previous_place.replace(to.clone()).unwrap_or_else(|| to.clone());
        let mut path = Path { velocity: Vec3::ZERO, from: to.clone(), to: to.clone() };

        if emitter.prewarm > 0.0 && emitter.emitting && !self.emitting && emitter.trigger == EmitterTrigger::Timed {
            let steps = ((emitter.prewarm / MAX_STEP).ceil() as u32).clamp(1, MAX_PREWARM_STEPS);
            for _ in 0..steps { self.step(emitter, around, &path, (0.0, 1.0), emitter.prewarm / steps as f32); }
            self.events.clear();
        }

        path.velocity = (to.translation - from.translation) / dt;
        path.from = from;
        let steps = ((dt / MAX_STEP).ceil() as u32).clamp(1, MAX_STEPS);
        let step = (dt / steps as f32).min(MAX_STEP);
        for index in 0..steps {
            let span = (index as f32 / steps as f32, (index + 1) as f32 / steps as f32);
            self.step(emitter, around, &path, span, step);
        }
        if emitter.trigger != EmitterTrigger::Timed { self.react(emitter, around, dt); }

        if around.listeners.contains(&EmitterTrigger::ParentFlight) {
            let to_world = Space::new(emitter, &around.place).to_world;
            let alive = self.slots.iter().filter(|particle| particle.is_alive());
            self.events.extend(alive.map(|particle| {
                let velocity = to_world.transform_vector3(particle.velocity);
                Event {
                    trigger: EmitterTrigger::ParentFlight,
                    position: to_world.transform_point3(particle.position),
                    velocity,
                    way: velocity * dt.min(particle.age),
                    normal: Vec3::ZERO,
                }
            }));
        }
        if self.count() == 0 {
            self.slots.clear();
            self.free.clear();
        }
        before + self.count() > 0
    }

    fn step(&mut self, emitter: &mut ParticleEmitter, around: &Surroundings<'_>, path: &Path, span: (f32, f32), dt: f32) {
        self.move_particles(emitter, around, dt);
        self.trails.follow(&self.slots, emitter.trail, dt);
        if emitter.trigger == EmitterTrigger::Timed { self.emit(emitter, around, path, span, dt); }
    }

    fn move_particles(&mut self, emitter: &ParticleEmitter, around: &Surroundings<'_>, dt: f32) {
        self.clock += dt;
        let clock = self.clock;
        let space = Space::new(emitter, &around.place);
        let turn = if emitter.local_space { around.place.rotation.inverse() } else { Quat::IDENTITY };
        let gravity = turn * emitter.gravity * space.scale;
        let center = if emitter.local_space { Vec3::ZERO } else { around.place.translation };
        let axis = turn * around.place.rotation * emitter.direction.normalize_or_zero();
        let (outward, around_axis) = (emitter.radial_force * space.scale, emitter.orbit_force * space.scale);
        let swirl_scale = (space.scale * emitter.turbulence_size.max(0.01)).max(1.0e-3).recip();
        let slowed = (-emitter.drag.max(0.0) * dt).exp();
        let radius = collision_radius(emitter) * mean_scale(around.place.scale);
        let obstacles = around.obstacles.filter(|_| emitter.collision != ParticleCollision::Ignore);

        let advance = |particle: &mut Particle| {
            if !particle.is_alive() { return; }
            particle.age += dt;
            particle.contact = Vec3::ZERO;
            if particle.stuck { return; }
            let mut force = gravity;
            if outward != 0.0 || around_axis != 0.0 {
                let away = (particle.position - center).normalize_or_zero();
                force += away * outward + axis.cross(away) * around_axis;
            }
            if emitter.turbulence != 0.0 {
                force += swirl(particle.position * swirl_scale, clock) * emitter.turbulence * space.scale;
            }
            particle.velocity = (particle.velocity + force * dt) * slowed;
            particle.angle += particle.spin * dt;

            let start = space.to_world.transform_point3(particle.position);
            particle.position += particle.velocity * dt;
            let Some(obstacles) = obstacles else { return; };
            let velocity = space.to_world.transform_vector3(particle.velocity);
            let speed = velocity.length();
            if !(speed > 0.0) { return; }
            let radius = radius * particle.size;
            let Some(hit) = obstacles(start, velocity * (dt + radius / speed)) else { return; };
            particle.position = space.from_world.transform_point3(hit.point + hit.normal * radius);
            particle.meet(emitter, &space, velocity, hit.normal);
        };
        // Small emitters are done before other cores would have started.
        self.slots.par_chunks_mut(PARTICLES_PER_TASK).for_each(|particles| particles.iter_mut().for_each(advance));

        let listens = |trigger| around.listeners.contains(&trigger);
        let (deaths, collisions) = (listens(EmitterTrigger::ParentDeath), listens(EmitterTrigger::ParentCollision));
        for (slot, particle) in self.slots.iter_mut().enumerate() {
            if !particle.is_alive() { continue; }
            let velocity = particle.velocity;
            let mut happened = |trigger| {
                self.events.push(Event {
                    trigger,
                    position: space.to_world.transform_point3(particle.position),
                    velocity: space.to_world.transform_vector3(velocity),
                    way: Vec3::ZERO,
                    normal: particle.contact,
                });
            };
            if collisions && particle.contact != Vec3::ZERO { happened(EmitterTrigger::ParentCollision); }
            if particle.age >= particle.lifetime {
                if deaths { happened(EmitterTrigger::ParentDeath); }
                particle.lifetime = 0.0;
                self.free.push(slot as u32);
            }
        }
    }

    /// Releases what is due in the part of this frame's path that lies between
    /// the fractions in `span`.
    fn emit(&mut self, emitter: &mut ParticleEmitter, around: &Surroundings<'_>, path: &Path, span: (f32, f32), dt: f32) {
        if !emitter.emitting {
            self.emitting = false;
            return;
        }
        let mut burst = 0;
        if !std::mem::replace(&mut self.emitting, true) {
            self.started = true;
            self.ended = false;
            self.time = 0.0;
            self.due = 0.0;
            burst = emitter.burst;
        }
        let left = if emitter.duration > 0.0 { (emitter.duration - self.time).clamp(0.0, dt) } else { dt };
        self.time += dt;
        self.due += emitter.rate.max(0.0) * left;
        let steady = self.due.floor();
        self.due -= steady;

        let burst = (burst as usize).min(self.room(emitter));
        for _ in 0..burst { self.release(emitter, around, &path.at(span.1, emitter), 0.0); }
        // A moving or fast emitter leaves an even trail instead of one clump
        // per frame.
        let steady = (steady as usize).min(self.room(emitter));
        for _ in 0..steady {
            let moment = self.random.unit();
            let origin = path.at(span.0 + (span.1 - span.0) * moment, emitter);
            self.release(emitter, around, &origin, dt * (1.0 - moment));
        }

        let over = if emitter.duration > 0.0 { self.time >= emitter.duration } else { emitter.rate <= 0.0 };
        if over {
            emitter.emitting = false;
            self.emitting = false;
            self.ended = true;
        }
    }

    /// Releases what the parent's particles trigger.
    fn react(&mut self, emitter: &ParticleEmitter, around: &Surroundings<'_>, dt: f32) {
        if !emitter.emitting { return; }
        self.started = true;
        for event in around.events {
            let flight = event.trigger == EmitterTrigger::ParentFlight;
            let count = match flight {
                true => (emitter.rate.max(0.0) * dt + self.random.unit()) as usize,
                false => emitter.burst as usize,
            };
            let rotation = match event.normal.try_normalize() {
                Some(normal) => Quat::from_rotation_arc(Vec3::Y, normal),
                None => around.place.rotation,
            };
            for _ in 0..count.min(self.room(emitter)) {
                let ago = if flight { self.random.unit() } else { 0.0 };
                let place = GlobalTransform { translation: event.position - event.way * ago, rotation, scale: around.place.scale };
                let origin = Origin { place, velocity: event.velocity };
                self.release(emitter, around, &origin, dt * ago);
            }
        }
    }

    fn room(&self, emitter: &ParticleEmitter) -> usize { (emitter.max_particles as usize).saturating_sub(self.count()) }

    /// Adds one particle that appeared `age` seconds ago.
    fn release(&mut self, emitter: &ParticleEmitter, around: &Surroundings<'_>, origin: &Origin, age: f32) {
        let random = &mut self.random;
        let lifetime = random.between(emitter.min_lifetime, emitter.max_lifetime);
        if !(lifetime > age && lifetime.is_finite()) { return; }
        let half = emitter.shape_size * 0.5;
        let offset = match emitter.shape {
            EmitterShape::Point => Vec3::ZERO,
            EmitterShape::Sphere => random.in_ball() * half,
            EmitterShape::SphereSurface => random.on_ball() * half,
            EmitterShape::Box => Vec3::new(random.signed(), random.signed(), random.signed()) * half,
            EmitterShape::Disc => random.on_disc() * half,
            EmitterShape::Ring => random.on_ring() * half,
        };
        let axis = emitter.direction.try_normalize().unwrap_or(Vec3::Y);
        let direction = random.direction(axis, emitter.spread.clamp(0.0, 180.0).to_radians());
        let speed = random.between(emitter.min_speed, emitter.max_speed);

        let place = &origin.place;
        let velocity = place.rotation * direction * speed * mean_scale(place.scale) + origin.velocity * emitter.inherit_velocity;
        let position = place.translation + place.rotation * (place.scale * offset) + velocity * age;
        if around.listeners.contains(&EmitterTrigger::ParentBirth) {
            self.events.push(Event { trigger: EmitterTrigger::ParentBirth, position, velocity, way: Vec3::ZERO, normal: Vec3::ZERO });
        }
        let space = Space::new(emitter, &around.place);
        let particle = Particle {
            position: space.from_world.transform_point3(position),
            velocity: space.from_world.transform_vector3(velocity),
            age,
            lifetime,
            size: 1.0 - emitter.size_variation.clamp(0.0, 1.0) * random.unit(),
            angle: random.signed() * emitter.start_angle.to_radians(),
            spin: random.signed() * emitter.spin.to_radians(),
            random: random.unit(),
            stuck: false,
            contact: Vec3::ZERO,
        };
        let slot = match self.free.pop() {
            Some(slot) => {
                self.slots[slot as usize] = particle;
                slot as usize
            }
            None => {
                self.slots.push(particle);
                self.slots.len() - 1
            }
        };
        if emitter.trail > 0.0 { self.trails.restart(slot, particle.position); }
    }

    /// Writes how every particle looks now, one per slot.
    pub(crate) fn draw(&self, emitter: &ParticleEmitter, place: &GlobalTransform, drawn: &mut Vec<BatchedParticle>, trails: &mut Vec<Vec3>) {
        let scale = mean_scale(place.scale) * emitter.size;
        let to_world = Space::new(emitter, place).to_world;
        let mesh = emitter.form == ParticleForm::Mesh;
        let pictures = emitter.sheet_columns.max(1).saturating_mul(emitter.sheet_rows.max(1)) as f32;
        let look = |particle: &Particle| {
            if !particle.is_alive() { return BatchedParticle::HIDDEN; }
            let life = (particle.age / particle.lifetime).min(1.0);
            let first = if emitter.sheet_random_start { (another(particle.random, 1) * pictures) as u32 } else { 0 };
            let (mut axis, mut rotation) = (Vec3::Y, particle.angle);
            if mesh {
                axis = Random::new(u64::from(particle.random.to_bits())).on_ball();
                // It turns with its entity.
                if emitter.local_space { (axis, rotation) = (place.rotation * Quat::from_axis_angle(axis, rotation)).to_axis_angle(); }
            }
            BatchedParticle {
                position: to_world.transform_point3(particle.position),
                size: emitter.size_over_life.at(life) * particle.size * scale,
                rotation,
                axis,
                color: emitter.start_color.at(particle.random) * emitter.color_over_life.at(life),
                stretch: to_world.transform_vector3(particle.velocity) * emitter.stretch,
                picture: first + (life * emitter.sheet_cycles.max(0.0) * pictures) as u32,
                life,
                random: another(particle.random, 2),
            }
        };
        self.slots.par_iter().with_min_len(PARTICLES_PER_TASK).map(look).collect_into_vec(drawn);

        trails.clear();
        if emitter.trail > 0.0 && !mesh {
            for (slot, particle) in self.slots.iter().enumerate() {
                trails.extend(self.trails.points(slot, particle.position).map(|point| to_world.transform_point3(point)));
            }
        }
    }
}

impl Particle {
    /// Reacts to a surface with this normal that it hit at this velocity, both
    /// in world space.
    fn meet(&mut self, emitter: &ParticleEmitter, space: &Space, velocity: Vec3, normal: Vec3) {
        let into = -velocity.dot(normal);
        if into > IMPACT_SPEED || emitter.collision != ParticleCollision::Bounce { self.contact = normal; }
        match emitter.collision {
            ParticleCollision::Ignore => {}
            ParticleCollision::Bounce => {
                // The harder it is pressed against the surface, the more it is
                // slowed down along it.
                let along = velocity + normal * into;
                let grip = emitter.friction.max(0.0) * (1.0 + emitter.bounce) * into;
                let slowed = along * (1.0 - grip / along.length().max(1.0e-6)).max(0.0);
                let after = slowed + normal * into * emitter.bounce;
                self.velocity = space.from_world.transform_vector3(after);
                self.spin *= after.length() / velocity.length();
            }
            ParticleCollision::Stick => {
                self.stuck = true;
                self.velocity = Vec3::ZERO;
            }
            ParticleCollision::Die => self.lifetime = self.lifetime.min(self.age),
        }
    }
}

/// How far from a surface particles stop, for one at full size. Pictures are
/// mostly empty towards their edges.
fn collision_radius(emitter: &ParticleEmitter) -> f32 {
    emitter.size.max(0.0) * if emitter.form == ParticleForm::Mesh { 0.5 } else { 0.2 }
}

/// The way of a timed emitter in one frame.
struct Path {
    from: GlobalTransform,
    to: GlobalTransform,
    velocity: Vec3,
}

/// Where a particle comes from, in world space.
struct Origin {
    place: GlobalTransform,
    velocity: Vec3,
}

impl Path {
    fn at(&self, fraction: f32, emitter: &ParticleEmitter) -> Origin {
        // Local particles have not been left behind on the way.
        if emitter.local_space { return Origin { place: self.to.clone(), velocity: Vec3::ZERO }; }
        let place = GlobalTransform {
            translation: self.from.translation.lerp(self.to.translation, fraction),
            rotation: self.from.rotation.slerp(self.to.rotation, fraction),
            scale: self.from.scale.lerp(self.to.scale, fraction),
        };
        Origin { place, velocity: self.velocity }
    }
}

/// Points that a trail is drawn through, besides the particle itself.
const KEPT_POINTS: usize = TRAIL_POINTS - 1;

/// Where every particle was at a few past moments, the same ones for all.
#[derive(Clone, Debug, Default)]
struct Trails {
    /// `KEPT_POINTS` per slot, in a ring that starts at `latest`.
    points: Vec<Vec3>,
    latest: usize,
    /// How far the next moment is, from 0 to 1.
    progress: f32,
}

impl Trails {
    fn follow(&mut self, slots: &[Particle], seconds: f32, dt: f32) {
        if !(seconds > 0.0) {
            self.points.clear();
            return;
        }
        // It was turned on just now.
        for slot in self.points.len() / KEPT_POINTS..slots.len() { self.restart(slot, slots[slot].position); }
        let interval = seconds / (KEPT_POINTS - 1) as f32;
        self.progress += dt / interval;
        // Older moments than that have left the trail again.
        self.progress = self.progress.min(KEPT_POINTS as f32 + self.progress.fract());
        while self.progress >= 1.0 {
            self.progress -= 1.0;
            self.latest = (self.latest + KEPT_POINTS - 1) % KEPT_POINTS;
            let ago = self.progress * interval;
            for (slot, particle) in slots.iter().enumerate() {
                self.points[slot * KEPT_POINTS + self.latest] = particle.position - particle.velocity * ago.min(particle.age);
            }
        }
    }

    /// Forgets the way of the particle that had this slot before.
    fn restart(&mut self, slot: usize, position: Vec3) {
        let start = slot * KEPT_POINTS;
        self.points.resize(self.points.len().max(start + KEPT_POINTS), position);
        self.points[start..start + KEPT_POINTS].fill(position);
    }

    /// The trail of a particle that is at `front`, from there to its end.
    fn points(&self, slot: usize, front: Vec3) -> [Vec3; TRAIL_POINTS] {
        let mut trail = [front; TRAIL_POINTS];
        let Some(kept) = self.points.get(slot * KEPT_POINTS..(slot + 1) * KEPT_POINTS) else { return trail; };
        for (index, point) in trail[1..].iter_mut().enumerate() { *point = kept[(self.latest + index) % KEPT_POINTS]; }
        // The end moves on between two moments too.
        trail[TRAIL_POINTS - 1] = trail[TRAIL_POINTS - 1].lerp(trail[TRAIL_POINTS - 2], self.progress);
        trail
    }
}

fn mean_scale(scale: Vec3) -> f32 { scale.abs().dot(Vec3::ONE) / 3.0 }

/// The sines of three angles to within a thousandth, many times as fast as the
/// exact ones.
fn sines(angles: Vec3A) -> Vec3A {
    let turns = angles * (0.5 * FRAC_1_PI);
    let turns = turns - turns.round();
    let parabola = turns * (8.0 - 16.0 * turns.abs());
    parabola * (0.775 + 0.225 * parabola.abs())
}

/// Air that flows in eddies from a unit across down to a few tenths. No
/// component depends on its own axis, so the flow has no sinks for particles to
/// collect in.
fn swirl(position: Vec3, time: f32) -> Vec3 {
    const PHASES: Vec3A = Vec3A::new(0.4, 1.9, 3.1);
    let position = Vec3A::from(position);
    let eddies = |frequency: f32, speed: f32| {
        let p = position * frequency - Vec3A::Y * time * speed;
        let drift = time * speed * 0.7 + FRAC_PI_2;
        (sines(p.yzx() + PHASES) + sines(p.zxy() * 1.7 - PHASES * 2.0 + drift)) * 0.5
    };
    (eddies(2.6, 0.9) * 0.5 + eddies(8.3, 3.7) * 0.8).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Curve, Gradient};
    use glam::Vec4;

    /// Straight up at one unit per second, for ten seconds, all alike.
    fn steady(rate: f32) -> ParticleEmitter {
        ParticleEmitter {
            rate,
            spread: 0.0,
            min_speed: 1.0,
            max_speed: 1.0,
            min_lifetime: 10.0,
            max_lifetime: 10.0,
            ..ParticleEmitter::default()
        }
    }

    fn at(x: f32) -> Surroundings<'static> {
        let place = GlobalTransform { translation: Vec3::X * x, ..GlobalTransform::default() };
        Surroundings { place, obstacles: None, events: &[], listeners: &[] }
    }

    fn run(particles: &mut Particles, emitter: &mut ParticleEmitter, seconds: f32, frames: usize) {
        run_in(particles, emitter, &at(0.0), seconds, frames);
    }

    fn run_in(particles: &mut Particles, emitter: &mut ParticleEmitter, around: &Surroundings<'_>, seconds: f32, frames: usize) {
        for _ in 0..frames { particles.advance(emitter, around, seconds / frames as f32); }
    }

    fn drawn(particles: &Particles, emitter: &ParticleEmitter, around: &Surroundings<'_>) -> (Vec<BatchedParticle>, Vec<Vec3>) {
        let (mut drawn, mut trails) = Default::default();
        particles.draw(emitter, &around.place, &mut drawn, &mut trails);
        (drawn, trails)
    }

    /// The ground at a height of zero.
    fn ground(from: Vec3, way: Vec3) -> Option<Hit> {
        let share = -from.y / way.y;
        (way.y < 0.0 && (0.0..=1.0).contains(&share)).then(|| Hit { point: from + way * share, normal: Vec3::Y })
    }

    #[test]
    fn the_rate_does_not_depend_on_the_frame_rate() {
        for frames in [20, 60, 1000] {
            let (mut particles, mut emitter) = (Particles::new(1), steady(50.0));
            run(&mut particles, &mut emitter, 2.0, frames);
            assert!(particles.count().abs_diff(100) <= 1, "{} particles at {frames} frames", particles.count());
        }
    }

    #[test]
    fn a_burst_stops_by_itself_and_repeats_when_turned_on_again() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter { burst: 30, min_lifetime: 0.5, max_lifetime: 0.5, ..steady(0.0) };
        run(&mut particles, &mut emitter, 0.1, 5);
        assert_eq!((particles.count(), emitter.emitting), (30, false));
        run(&mut particles, &mut emitter, 1.0, 30);
        assert_eq!(particles.count(), 0);
        emitter.emitting = true;
        run(&mut particles, &mut emitter, 0.1, 5);
        assert_eq!(particles.count(), 30);
    }

    #[test]
    fn a_duration_ends_emission_at_the_right_moment() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter { duration: 0.55, ..steady(100.0) };
        run(&mut particles, &mut emitter, 1.0, 10);
        assert!(!emitter.emitting);
        assert!(particles.count().abs_diff(55) <= 1, "{}", particles.count());
    }

    #[test]
    fn a_prewarmed_effect_starts_as_if_it_had_been_running() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter { prewarm: 1.5, ..steady(40.0) };
        particles.advance(&mut emitter, &at(0.0), 0.01);
        assert!(particles.count().abs_diff(60) <= 1, "{}", particles.count());
        assert!(particles.slots.iter().any(|particle| particle.position.y > 1.3));
        run(&mut particles, &mut emitter, 1.0, 30);
        assert!(particles.count().abs_diff(100) <= 2, "only once: {}", particles.count());
    }

    #[test]
    fn time_can_pass_faster_or_not_at_all() {
        let height = |time_scale: f32| {
            let mut particles = Particles::new(1);
            let mut emitter = ParticleEmitter { burst: 1, time_scale, ..steady(0.0) };
            run(&mut particles, &mut emitter, 1.0, 60);
            particles.slots.first().map(|particle| particle.position.y)
        };
        assert!((height(2.0).unwrap() - 2.0).abs() < 0.05);
        assert_eq!(height(0.0), None);
    }

    #[test]
    fn the_limit_holds_and_free_places_are_used_again() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter { max_particles: 40, min_lifetime: 0.2, max_lifetime: 0.4, ..steady(1000.0) };
        for _ in 0..200 {
            run(&mut particles, &mut emitter, 0.02, 1);
            assert!(particles.count() <= 40);
        }
        assert!(particles.count() > 30);
        assert!(particles.slots.len() <= 40, "{} places", particles.slots.len());
    }

    #[test]
    fn particles_fly_like_thrown_balls() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter { burst: 1, gravity: Vec3::NEG_Y * 9.8, min_speed: 5.0, max_speed: 5.0, ..steady(0.0) };
        run(&mut particles, &mut emitter, 1.0, 400);
        let height = particles.slots[0].position.y;
        assert!((height - (5.0 - 4.9)).abs() < 0.05, "{height}");
    }

    #[test]
    fn forces_push_away_from_and_around_the_emitter() {
        let end = |radial_force, orbit_force| {
            let mut particles = Particles::new(1);
            let mut emitter = ParticleEmitter { burst: 1, shape: EmitterShape::Ring, min_speed: 0.0, max_speed: 0.0, radial_force, orbit_force, ..steady(0.0) };
            particles.advance(&mut emitter, &at(0.0), 1.0e-4);
            let start = particles.slots[0].position;
            assert!((start.length() - 0.5).abs() < 1.0e-3);
            run(&mut particles, &mut emitter, 0.2, 100);
            (start, particles.slots[0].position)
        };
        let (start, away) = end(5.0, 0.0);
        assert!(away.length() > 0.55 && away.normalize().dot(start.normalize()) > 0.999);
        let (start, around) = end(0.0, 5.0);
        assert!(Vec3::Y.dot(start.cross(around)) > 0.0 && around.y.abs() < 1.0e-3);
    }

    #[test]
    fn a_moving_emitter_leaves_an_even_trail() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter { min_speed: 0.0, max_speed: 0.0, ..steady(400.0) };
        particles.advance(&mut emitter, &at(0.0), 0.001);
        particles.advance(&mut emitter, &at(10.0), 0.1);
        for start in [0.0, 2.5, 5.0, 7.5] {
            let part = start..start + 2.5;
            let count = particles.slots.iter().filter(|particle| part.contains(&particle.position.x)).count();
            assert!((4..=16).contains(&count), "{count} of 40 particles in {part:?}");
        }
    }

    #[test]
    fn particles_can_take_on_the_emitter_s_velocity() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter { inherit_velocity: 0.5, ..steady(100.0) };
        particles.advance(&mut emitter, &at(0.0), 0.01);
        particles.advance(&mut emitter, &at(0.4), 0.1);
        let velocity = particles.slots.last().unwrap().velocity;
        assert!(velocity.abs_diff_eq(Vec3::new(2.0, 1.0, 0.0), 1.0e-3), "{velocity}");
    }

    #[test]
    fn only_local_particles_follow_their_entity() {
        for local_space in [false, true] {
            let mut particles = Particles::new(1);
            let mut emitter = ParticleEmitter { burst: 1, local_space, min_speed: 0.0, max_speed: 0.0, ..steady(0.0) };
            particles.advance(&mut emitter, &at(0.0), 0.01);
            particles.advance(&mut emitter, &at(3.0), 0.01);
            let seen = drawn(&particles, &emitter, &at(3.0)).0[0].position.x;
            assert_eq!(seen, if local_space { 3.0 } else { 0.0 });
        }
    }

    #[test]
    fn an_effect_keeps_its_shape_when_its_entity_is_scaled() {
        for local_space in [false, true] {
            let seen = |scale: f32| {
                let mut around = at(0.0);
                around.place.scale = Vec3::splat(scale);
                let mut particles = Particles::new(1);
                let mut emitter = ParticleEmitter {
                    burst: 1, local_space, shape: EmitterShape::Box, spread: 60.0, turbulence: 1.0, orbit_force: 1.0,
                    gravity: Vec3::NEG_Y, drag: 0.3, ..steady(0.0)
                };
                run_in(&mut particles, &mut emitter, &around, 1.0, 60);
                drawn(&particles, &emitter, &around).0[0]
            };
            let (small, large) = (seen(1.0), seen(3.0));
            assert!((small.position * 3.0).abs_diff_eq(large.position, 1.0e-2), "{small:?} {large:?}");
            assert!((small.size * 3.0 - large.size).abs() < 1.0e-4);
        }
    }

    #[test]
    fn size_and_color_change_over_a_life() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter {
            burst: 1,
            size: 2.0,
            size_over_life: Curve::new([[0.0, 0.5], [1.0, 1.5]]),
            start_color: Gradient::constant(Vec4::new(0.5, 1.0, 1.0, 1.0)),
            color_over_life: Gradient::new([[0.0, 1.0, 0.0, 0.0, 0.0], [0.5, 0.0, 0.0, 1.0, 1.0]]),
            ..steady(0.0)
        };
        let mut seen = |seconds: f32| {
            run(&mut particles, &mut emitter, seconds, 100);
            drawn(&particles, &emitter, &at(0.0)).0[0]
        };
        let young = seen(1.0);
        assert!(young.color.abs_diff_eq(Vec4::new(0.4, 0.0, 0.2, 0.2), 0.02) && (young.size - 1.2).abs() < 0.02, "{young:?}");
        let old = seen(8.0);
        assert!(old.color.abs_diff_eq(Vec4::new(0.0, 0.0, 1.0, 1.0), 0.02) && (old.size - 2.8).abs() < 0.02, "{old:?}");
        assert!((old.life - 0.9).abs() < 0.01);
    }

    #[test]
    fn particles_pick_different_colors_and_pictures() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter {
            burst: 200,
            start_color: Gradient::new([[0.0, 0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0, 1.0, 1.0]]),
            color_over_life: Gradient::constant(Vec4::ONE),
            sheet_columns: 4,
            sheet_rows: 2,
            sheet_cycles: 0.0,
            sheet_random_start: true,
            ..steady(0.0)
        };
        run(&mut particles, &mut emitter, 5.0, 200);
        let count = |of: &dyn Fn(&BatchedParticle) -> bool| drawn(&particles, &emitter, &at(0.0)).0.iter().filter(|particle| of(particle)).count();
        for picture in 0..8 { assert!((10..=45).contains(&count(&|particle| particle.picture == picture))); }
        assert!((60..=140).contains(&count(&|particle| particle.color.x < 0.5)));

        (emitter.sheet_random_start, emitter.sheet_cycles) = (false, 2.0);
        let seen = drawn(&particles, &emitter, &at(0.0)).0;
        assert!(seen.iter().all(|particle| particle.picture.abs_diff(8) <= 1), "halfway through 16 pictures");
    }

    #[test]
    fn particles_bounce_lower_every_time_and_come_to_rest_on_the_ground() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter {
            burst: 1, size: 0.1, direction: Vec3::X, min_speed: 2.0, max_speed: 2.0, gravity: Vec3::NEG_Y * 10.0,
            collision: ParticleCollision::Bounce, bounce: 0.5, friction: 0.4, spin: 300.0, ..steady(0.0)
        };
        let mut around = at(0.0);
        around.place.translation.y = 1.0;
        around.obstacles = Some(&ground);
        let (mut heights, mut impacts) = (Vec::new(), 0);
        around.listeners = &[EmitterTrigger::ParentCollision];
        for _ in 0..500 {
            particles.advance(&mut emitter, &around, 0.01);
            impacts += particles.events(EmitterTrigger::ParentCollision).count();
            heights.push(particles.slots[0].position.y);
        }
        let highest = |from: usize| heights[from..].iter().copied().fold(0.0, f32::max);
        assert!(heights.iter().all(|height| *height > 0.0));
        // It falls for 0.45 seconds and is up again, a quarter as high, 0.22 later.
        assert!((0.2..0.32).contains(&highest(46)), "{}", highest(46));
        assert!((2..=6).contains(&impacts), "resting is no impact: {impacts}");
        let rest = particles.slots[0];
        assert!((rest.position.y - 0.02).abs() < 0.01 && rest.velocity.length() < 0.12 && rest.spin.abs() < 0.05, "{rest:?}");
    }

    #[test]
    fn particles_can_stick_or_die_where_they_hit() {
        for collision in [ParticleCollision::Stick, ParticleCollision::Die] {
            let mut particles = Particles::new(1);
            let mut emitter = ParticleEmitter { burst: 10, direction: Vec3::NEG_Y, collision, spin: 90.0, ..steady(0.0) };
            let mut around = at(0.0);
            around.place.translation.y = 0.5;
            around.obstacles = Some(&ground);
            around.listeners = &[EmitterTrigger::ParentDeath];
            run_in(&mut particles, &mut emitter, &around, 0.3, 10);
            assert_eq!(particles.count(), 10);
            let mut deaths = 0;
            for _ in 0..30 {
                particles.advance(&mut emitter, &around, 0.01);
                deaths += particles.events(EmitterTrigger::ParentDeath).filter(|event| event.position.y.abs() < 0.1).count();
            }
            if collision == ParticleCollision::Stick {
                assert!(particles.slots.iter().all(|particle| particle.stuck && particle.position.y < 0.1));
            } else {
                assert_eq!((particles.count(), deaths), (0, 10));
            }
        }
    }

    #[test]
    fn local_particles_collide_with_the_world() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter { burst: 1, direction: Vec3::NEG_Y, local_space: true, collision: ParticleCollision::Stick, ..steady(0.0) };
        let mut around = at(0.0);
        around.place.translation.y = 1.0;
        around.place.scale = Vec3::splat(2.0);
        around.obstacles = Some(&ground);
        run_in(&mut particles, &mut emitter, &around, 1.0, 50);
        let height = drawn(&particles, &emitter, &around).0[0].position.y;
        assert!((0.0..0.1).contains(&height), "{height}");
    }

    #[test]
    fn particles_trigger_other_emitters() {
        let listeners = [EmitterTrigger::ParentBirth, EmitterTrigger::ParentDeath, EmitterTrigger::ParentFlight];
        let mut parent = Particles::new(1);
        let mut rocket = ParticleEmitter { burst: 2, min_lifetime: 0.5, max_lifetime: 0.5, min_speed: 4.0, max_speed: 4.0, ..steady(0.0) };
        let mut children = listeners.map(|trigger| {
            (Particles::new(2), ParticleEmitter { trigger, burst: 5, inherit_velocity: 1.0, min_speed: 0.0, max_speed: 0.0, ..steady(100.0) })
        });
        for _ in 0..40 {
            parent.advance(&mut rocket, &Surroundings { listeners: &listeners, ..at(0.0) }, 0.02);
            for (particles, emitter) in &mut children {
                let events: Vec<Event> = parent.events(emitter.trigger).collect();
                particles.advance(emitter, &Surroundings { events: &events, ..at(0.0) }, 0.02);
            }
        }
        let [birth, death, flight] = &children.map(|(particles, _)| particles);
        assert_eq!((birth.count(), death.count()), (10, 10));
        assert!(birth.slots.iter().all(|particle| (particle.velocity.y - 4.0).abs() < 1.0e-3));
        // Two rockets for half a second.
        assert!((75..=115).contains(&flight.count()), "{}", flight.count());
        assert!(death.slots.iter().all(|particle| particle.position.y > 1.9));
    }

    #[test]
    fn a_trail_ends_where_the_particle_was_so_many_seconds_ago() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter { burst: 3, trail: 0.4, max_particles: 3, min_lifetime: 1.0, max_lifetime: 1.0, ..steady(0.0) };
        for frame in 1..60 {
            particles.advance(&mut emitter, &at(0.0), 1.0 / 60.0);
            let (_, trails) = drawn(&particles, &emitter, &at(0.0));
            assert_eq!(trails.len(), 3 * TRAIL_POINTS);
            let (front, end) = (trails[0].y, trails[TRAIL_POINTS - 1].y);
            let expected = (front - 0.4).max(0.0);
            assert!((end - expected).abs() < 0.02, "frame {frame}: from {front} to {end} instead of {expected}");
            assert!(trails[..TRAIL_POINTS].windows(2).all(|pair| pair[0].y >= pair[1].y - 1.0e-4));
        }
        run(&mut particles, &mut emitter, 0.2, 10);
        emitter.emitting = true;
        particles.advance(&mut emitter, &at(5.0), 0.01);
        let (_, trails) = drawn(&particles, &emitter, &at(5.0));
        assert!(trails.iter().all(|point| point.x == trails[0].x), "a new particle starts without the old one's trail");
    }

    #[test]
    fn a_preview_repeats_an_effect_that_ended() {
        let mut particles = Particles::new(1);
        let stored = ParticleEmitter { burst: 4, min_lifetime: 0.2, max_lifetime: 0.2, ..steady(0.0) };
        let counts: Vec<usize> = (0..60)
            .map(|_| {
                let mut emitter = stored.clone();
                particles.repeat(&mut emitter, 0.02, 0.5);
                particles.advance(&mut emitter, &at(0.0), 0.02);
                particles.count()
            })
            .collect();
        let starts = counts.windows(2).filter(|pair| pair[0] == 0 && pair[1] == 4).count();
        assert_eq!((counts[0], starts), (4, 1), "{counts:?}");
    }

    #[test]
    fn the_fast_sines_are_close_enough() {
        for step in -4000..4000 {
            let angle = step as f32 * 0.01;
            assert!((sines(Vec3A::splat(angle)) - angle.sin()).abs().max_element() < 0.0015, "at {angle}");
        }
    }

    #[test]
    fn a_long_hitch_does_not_blow_the_effect_apart() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter { turbulence: 5.0, drag: 50.0, ..steady(100.0) };
        run(&mut particles, &mut emitter, 30.0, 1);
        assert!(particles.count() <= 28, "{} at once", particles.count());
        assert!(particles.slots.iter().all(|particle| particle.position.is_finite() && particle.position.length() < 1.0));
    }
}
