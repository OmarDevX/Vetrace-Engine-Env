use glam::{Quat, Vec3};
use rayon::prelude::*;
use vetrace_core::GlobalTransform;
use vetrace_render::BatchedSprite;

use crate::random::Random;
use crate::{EmitterShape, ParticleEmitter};

/// The live particles of an emitter. The plugin adds this next to every
/// [`ParticleEmitter`].
#[derive(Clone, Debug)]
pub struct Particles {
    /// A particle keeps its slot for life, and free slots are used again, so
    /// that the renderer can tell which particle is which.
    slots: Vec<Particle>,
    free: Vec<u32>,
    random: Random,
    /// Whether it was emitting after the last step.
    emitting: bool,
    /// Whether it ever has.
    started: bool,
    /// Seconds since it started emitting.
    time: f32,
    /// Seconds since it was created, which moves the swirling air along.
    clock: f32,
    /// The part of a particle that is still due.
    due: f32,
    previous_place: Option<GlobalTransform>,
}

#[derive(Clone, Copy, Debug)]
struct Particle {
    position: Vec3,
    velocity: Vec3,
    age: f32,
    /// Zero for a free slot.
    lifetime: f32,
    size: f32,
    rotation: f32,
    spin: f32,
}

impl Particle {
    fn is_alive(&self) -> bool { self.lifetime > 0.0 }
}

/// Longest step that is still simulated in one go, in seconds.
const MAX_STEP: f32 = 1.0 / 30.0;
/// Most steps per frame. After a longer hitch, particles run in slow motion.
const MAX_STEPS: u32 = 8;
const PARTICLES_PER_TASK: usize = 2048;

impl Particles {
    pub(crate) fn new(seed: u64) -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            random: Random::new(seed),
            emitting: false,
            started: false,
            time: 0.0,
            clock: 0.0,
            due: 0.0,
            previous_place: None,
        }
    }

    /// How many particles are alive.
    pub fn count(&self) -> usize { self.slots.len() - self.free.len() }

    /// Whether the effect ran and nothing of it is left.
    pub(crate) fn is_done(&self, emitter: &ParticleEmitter) -> bool {
        self.started && !emitter.emitting && self.count() == 0
    }

    /// Advances by `dt` seconds. Returns whether anything may look different.
    pub(crate) fn advance(&mut self, emitter: &mut ParticleEmitter, place: &GlobalTransform, dt: f32) -> bool {
        // Paused, or a frame of a loop that keeps its own time.
        if !(dt > 0.0 && dt.is_finite()) { return false; }
        let before = self.count();
        let steps = ((dt / MAX_STEP).ceil() as u32).clamp(1, MAX_STEPS);
        let step = (dt / steps as f32).min(MAX_STEP);
        let from = self.previous_place.replace(place.clone()).unwrap_or_else(|| place.clone());
        for index in 0..steps {
            self.move_particles(emitter, place, step);
            let (start, end) = (index as f32 / steps as f32, (index + 1) as f32 / steps as f32);
            self.emit(emitter, &from, place, (start, end), step);
        }
        if self.count() == 0 {
            self.slots.clear();
            self.free.clear();
        }
        before + self.count() > 0
    }

    fn move_particles(&mut self, emitter: &ParticleEmitter, place: &GlobalTransform, dt: f32) {
        self.clock += dt;
        let gravity = if emitter.local_space { place.rotation.inverse() * emitter.gravity } else { emitter.gravity };
        let slowed = (-emitter.drag.max(0.0) * dt).exp();
        let clock = self.clock;
        let advance = |particle: &mut Particle| {
            particle.age += dt;
            let mut force = gravity;
            if emitter.turbulence != 0.0 { force += swirl(particle.position, clock) * emitter.turbulence; }
            particle.velocity = (particle.velocity + force * dt) * slowed;
            particle.position += particle.velocity * dt;
            particle.rotation += particle.spin * dt;
        };
        // Small emitters are done before other cores would have started.
        self.slots.par_chunks_mut(PARTICLES_PER_TASK).for_each(|particles| particles.iter_mut().for_each(advance));
        for (slot, particle) in self.slots.iter_mut().enumerate() {
            if particle.is_alive() && particle.age >= particle.lifetime {
                particle.lifetime = 0.0;
                self.free.push(slot as u32);
            }
        }
    }

    /// Releases what is due in the part of this frame's way `from` → `to` that
    /// lies between the fractions in `span`.
    fn emit(&mut self, emitter: &mut ParticleEmitter, from: &GlobalTransform, to: &GlobalTransform, span: (f32, f32), dt: f32) {
        if !emitter.emitting {
            self.emitting = false;
            return;
        }
        let mut burst = 0;
        if !std::mem::replace(&mut self.emitting, true) {
            self.started = true;
            self.time = 0.0;
            self.due = 0.0;
            burst = emitter.burst;
        }
        let left = if emitter.duration > 0.0 { (emitter.duration - self.time).clamp(0.0, dt) } else { dt };
        self.time += dt;
        self.due += emitter.rate.max(0.0) * left;
        let steady = self.due.floor();
        self.due -= steady;

        let room = (emitter.max_particles as usize).saturating_sub(self.count());
        let burst = (burst as usize).min(room);
        for _ in 0..burst { self.release(emitter, from, to, span.1, 0.0); }
        // A moving or fast emitter leaves an even trail instead of one clump
        // per frame.
        let steady = (steady as usize).min(room - burst);
        for _ in 0..steady {
            let moment = self.random.unit();
            self.release(emitter, from, to, span.0 + (span.1 - span.0) * moment, dt * (1.0 - moment));
        }

        let over = if emitter.duration > 0.0 { self.time >= emitter.duration } else { emitter.rate <= 0.0 };
        if over {
            emitter.emitting = false;
            self.emitting = false;
        }
    }

    /// Adds one particle that appeared `age` seconds ago, when the emitter was
    /// a `fraction` of its way `from` → `to`.
    fn release(&mut self, emitter: &ParticleEmitter, from: &GlobalTransform, to: &GlobalTransform, fraction: f32, age: f32) {
        let random = &mut self.random;
        let lifetime = random.between(emitter.min_lifetime, emitter.max_lifetime);
        if !(lifetime > age && lifetime.is_finite()) { return; }
        let half = emitter.shape_size * 0.5;
        let offset = match emitter.shape {
            EmitterShape::Point => Vec3::ZERO,
            EmitterShape::Sphere => random.in_ball() * half,
            EmitterShape::Box => Vec3::new(random.signed(), random.signed(), random.signed()) * half,
            EmitterShape::Disc => random.on_disc() * half,
        };
        let axis = emitter.direction.try_normalize().unwrap_or(Vec3::Y);
        let direction = random.direction(axis, emitter.spread.clamp(0.0, 180.0).to_radians());
        let mut velocity = direction * random.between(emitter.min_speed, emitter.max_speed);
        let mut position = offset;
        if !emitter.local_space {
            let rotation = from.rotation.slerp(to.rotation, fraction);
            let scale = from.scale.lerp(to.scale, fraction);
            position = from.translation.lerp(to.translation, fraction) + rotation * (scale * offset);
            velocity = rotation * velocity * mean_scale(scale);
        }
        let turned = emitter.spin != 0.0;
        let particle = Particle {
            position: position + velocity * age,
            velocity,
            age,
            lifetime,
            size: 1.0 - emitter.size_variation.clamp(0.0, 1.0) * random.unit(),
            rotation: if turned { random.between(0.0, std::f32::consts::TAU) } else { 0.0 },
            spin: random.signed() * emitter.spin.to_radians(),
        };
        match self.free.pop() {
            Some(slot) => self.slots[slot as usize] = particle,
            None => self.slots.push(particle),
        }
    }

    /// Writes how every particle looks now, one sprite per slot.
    pub(crate) fn draw(&self, emitter: &ParticleEmitter, place: &GlobalTransform, sprites: &mut Vec<BatchedSprite>) {
        let scale = mean_scale(place.scale);
        let (rotation, translation) = if emitter.local_space {
            (place.rotation, place.translation)
        } else {
            (Quat::IDENTITY, Vec3::ZERO)
        };
        let local_scale = if emitter.local_space { place.scale } else { Vec3::ONE };
        sprites.clear();
        sprites.extend(self.slots.iter().map(|particle| {
            if !particle.is_alive() { return BatchedSprite::HIDDEN; }
            let life = particle.age / particle.lifetime;
            let mut color = emitter.start_color.lerp(emitter.end_color, life);
            color.w *= ramp(life, emitter.fade_in) * ramp(1.0 - life, emitter.fade_out);
            let size = emitter.start_size + (emitter.end_size - emitter.start_size) * life;
            BatchedSprite {
                position: translation + rotation * (local_scale * particle.position),
                size: size * particle.size * scale,
                rotation: particle.rotation,
                color,
                stretch: rotation * (local_scale * particle.velocity) * emitter.stretch,
            }
        }));
    }
}

fn ramp(value: f32, length: f32) -> f32 { if length > 0.0 { (value / length).min(1.0) } else { 1.0 } }

fn mean_scale(scale: Vec3) -> f32 { scale.abs().dot(Vec3::ONE) / 3.0 }

/// Air that flows in eddies from a unit across down to a few tenths. No
/// component depends on its own axis, so the flow has no sinks for particles to
/// collect in.
fn swirl(position: Vec3, time: f32) -> Vec3 {
    let eddies = |frequency: f32, speed: f32| {
        let p = position * frequency - Vec3::Y * time * speed;
        let wave = |a: f32, b: f32, phase: f32| (a + phase).sin() + (b * 1.7 - phase * 2.0 + time * speed * 0.7).cos();
        Vec3::new(wave(p.y, p.z, 0.4), wave(p.z, p.x, 1.9), wave(p.x, p.y, 3.1)) * 0.5
    };
    eddies(2.6, 0.9) * 0.5 + eddies(8.3, 3.7) * 0.8
}

#[cfg(test)]
mod tests {
    use super::*;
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

    fn at(x: f32) -> GlobalTransform { GlobalTransform { translation: Vec3::X * x, ..GlobalTransform::default() } }

    fn run(particles: &mut Particles, emitter: &mut ParticleEmitter, seconds: f32, frames: usize) {
        for _ in 0..frames { particles.advance(emitter, &at(0.0), seconds / frames as f32); }
    }

    fn sprites(particles: &Particles, emitter: &ParticleEmitter, place: &GlobalTransform) -> Vec<BatchedSprite> {
        let mut sprites = Vec::new();
        particles.draw(emitter, place, &mut sprites);
        sprites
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
    fn only_local_particles_follow_their_entity() {
        for local_space in [false, true] {
            let mut particles = Particles::new(1);
            let mut emitter = ParticleEmitter { burst: 1, local_space, min_speed: 0.0, max_speed: 0.0, ..steady(0.0) };
            particles.advance(&mut emitter, &at(0.0), 0.01);
            particles.advance(&mut emitter, &at(3.0), 0.01);
            let seen = sprites(&particles, &emitter, &at(3.0))[0].position.x;
            assert_eq!(seen, if local_space { 3.0 } else { 0.0 });
        }
    }

    #[test]
    fn size_and_color_change_over_a_life() {
        let mut particles = Particles::new(1);
        let mut emitter = ParticleEmitter {
            burst: 1,
            start_size: 1.0,
            end_size: 3.0,
            start_color: Vec4::new(1.0, 0.0, 0.0, 1.0),
            end_color: Vec4::new(0.0, 0.0, 1.0, 1.0),
            fade_in: 0.2,
            fade_out: 0.2,
            ..steady(0.0)
        };
        let mut seen = |seconds: f32| {
            run(&mut particles, &mut emitter, seconds, 100);
            sprites(&particles, &emitter, &at(0.0))[0]
        };
        // A tenth of its life: half faded in.
        let young = seen(1.0);
        assert!((young.color.w - 0.5).abs() < 0.02 && (young.size - 1.2).abs() < 0.02, "{young:?}");
        let middle = seen(4.0);
        assert!(middle.color.abs_diff_eq(Vec4::new(0.5, 0.0, 0.5, 1.0), 0.02), "{middle:?}");
        let old = seen(4.0);
        assert!((old.color.w - 0.5).abs() < 0.02 && (old.size - 2.8).abs() < 0.02, "{old:?}");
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
