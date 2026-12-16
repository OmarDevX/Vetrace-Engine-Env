# Midnight Mall environment attribution

**[Shopping Mall Interior](https://vinish.dev/free-3d-models/public-place-scenes/shopping-mall-interior)**
by **[vinish.dev](https://vinish.dev/free-3d-models/)**, under the
[Creative Commons Attribution 4.0 International license](https://creativecommons.org/licenses/by/4.0/).

The bundled GLB is the unchanged complete
[publisher download](https://locations.vinish.dev/shopping-mall-interior/shopping-mall-interior.glb).
The asset also contains its own copyright and license information in the GLB
metadata. Last Lantern adds separate game lighting, pawn seats, evidence and
HUD actors, a ground-floor collision layout, and an off-map detention room.
Its model is lowered 2.15 m to align the author's ground surface with Vetrace's
Y=0 field. Gallery levels remain part of the rendered source, but this version
only plays on the ground floor.

`shopping-mall-lit.glb` is a Last Lantern derivative of the same CC BY 4.0
asset. It retains the author's world geometry, node layout and source material
textures, adds nonoverlapping UV2 coordinates, and embeds a new Cycles
lighting/ambient-occlusion texture. Some mesh instances become distinct
meshes to carry their own atlas coordinates. Vetrace reads RGB as
sqrt-encoded diffuse illumination and alpha as geometric visibility. The
original GLB is kept for attribution, rebakes and fallback.
