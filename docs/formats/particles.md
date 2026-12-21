# Wallpaper Engine Particle System Format (`particles/*.json`)

Clean-room specification written from public documentation and observed runtime JSON structure.

## Top-Level Fields
A particle preset JSON file defines a single particle emitter system referenced by a `scene.json` object's `"particle"` field:

- `maxcount` (`u32`): Maximum simultaneous live particles (default `128`).
- `starttime` (`f32`): Pre-warm simulation duration in seconds executed at startup so particles are immediately visible at `t = 0`.
- `sequencemultiplier` (`f32`, optional): Playback rate multiplier for spritesheet `.tex` animations (`TEXS`).
- `animationmode` (`String`, optional): `"sequence"` (default), `"randomframe"`, or `null`.
- `material` (`String`): Relative path to `materials/*.json` defining the particle texture and blend mode (`additive`, `translucent`, `normal`, `screen`).
- `flags` (`u32`, optional): Bitfield (`0x04` = world/perspective orientation hints).
- `emitter` (`Vec<Emitter>`): Spawn generators.
- `initializer` (`Vec<Initializer>`): Per-particle spawn attribute initializers.
- `operator` (`Vec<Operator>`): Per-frame simulation integrators & curve modifiers.
- `renderer` (`Vec<Renderer>`): Visual geometry modes (`sprite`, `spritetrail`, `rope`).
- `controlpoint` (`Vec<ControlPoint>`): Optional spatial anchors (`id` 0..7, `offset`, `flags`).
- `children` (`Vec<ChildParticle>`, optional): Sub-emitters (e.g. `eventfollow` trails).

## Emitters (`emitter[]`)
- `sphererandom`: Spawns within an ellipsoidal shell defined by `origin` (`"x y z"`), `directions` (`"dx dy dz"`), `distancemin`, `distancemax` (scalar or `"x y z"`), at `rate` particles/sec (plus optional `instantaneous` initial burst).
- `boxrandom`: Spawns uniformly inside a box centered at `origin` with extents `distancemin..distancemax` scaled by `directions`.

## Initializers (`initializer[]`)
- `lifetimerandom`: Random lifetime in `[min, max]` seconds.
- `sizerandom`: Random base quad size in `[min, max]` scene units.
- `alpharandom`: Random base opacity in `[min, max]` (`0.0..1.0`).
- `colorrandom`: Random base RGB color interpolated between `min` and `max` (`"r g b"` in **`0..255`** range!).
- `velocityrandom`: Random initial velocity `"x y z"` in `[min, max]` scene units/sec.
- `turbulentvelocityrandom`: Random initial velocity magnitude in `[speedmin, speedmax]` with directional noise (`scale`, `offset`, `timescale`).
- `rotationrandom`: Random initial Euler rotation (`min..max` radians; defaults to full `0..2π` on Z if omitted).
- `angularvelocityrandom`: Random angular velocity `"x y z"` in `[min, max]` rad/sec.

## Operators (`operator[]`)
- `movement`: Semi-implicit Euler position update with `gravity` (`"x y z"`) and velocity damping `drag`.
- `angularmovement`: Rotation update with `force` (`"x y z"`) and angular `drag`.
- `alphafade`: Multiplies particle alpha by a ramp-in `[0, fadeintime]` and ramp-out `[fadeouttime, 1]` over normalized lifetime `u = age / lifetime`.
- `sizechange`: Scales particle size linearly from `startvalue` to `endvalue` over normalized lifetime `[starttime, endtime]`.
- `colorchange`: Interpolates particle RGB tint from `startvalue` to `endvalue` (`"r g b"` in `0..1` or `0..255`) over `[starttime, endtime]`.
- `oscillatealpha` / `oscillatesize` / `oscillateposition`: Sinusoidal modulation using `frequencymin..frequencymax`, `scalemin..scalemax`, `phasemin..phasemax`.
- `turbulence`: Curl/sinusoidal velocity perturbation (`speedmin..speedmax`, `scale`, `timescale`).
- `vortex`: Tangential swirl force around `axis` and `offset` between `distanceinner` and `distanceouter`.

## Renderers (`renderer[]`)
- `sprite`: Rotated square billboard of side `size` centered on particle position.
- `spritetrail`: Velocity-aligned stretched quad (e.g. rain streaks) of width `size` and length `clamp(|vel| * length, size, maxlength)`.
- `rope`: Ribbon connecting sequential particles (can fall back to `spritetrail` for independent particles).

## Scene Object `instanceoverride`
A `scene.json` particle object may supply `instanceoverride` multipliers/overrides:
- `alpha`, `count`, `lifetime`, `rate`, `size`, `speed` (multiplicative scalars, default `1.0`).
- `color` / `colorn` (RGB tint override, `0..1` or `0..255`).
