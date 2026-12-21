# Clean-Room Specification: `scene.json`, Materials & Effects Model

> **Clean-Room Origin**: Written in our own words from Wallpaper Engine official documentation (`docs.wallpaperengine.io`) and public format analyses.

---

## 1. `scene.json` Root Structure

| Field | Type | Description |
|---|---|---|
| `camera` | `SceneCamera` | `center`, `eye`, `up` (`"x y z"` space-separated float strings) |
| `general` | `SceneGeneral` | `ambientcolor`, `skylightcolor`, `clearcolor`, `clearenabled`, `bloom`, `bloomstrength`, `bloomthreshold`, `bloomhdrfeather`, `bloomhdriterations`, `bloomhdrscatter`, `bloomhdrstrength`, `bloomhdrthreshold`, `camerafade`, `cameraparallax`, `cameraparallaxamount`, `cameraparallaxdelay`, `cameraparallaxmouseinfluence`, `camerapreview`, `camerashake`, `camerashakeamplitude`, `camerashakeroughness`, `camerashakespeed`, `fov`, `nearz`, `farz`, `orthogonalprojection` (`width`, `height`), `zoom` |
| `objects` | `Vec<SceneObject>` | Ordered list of scene nodes (image layers, particle systems, sound layers, text layers, light layers, composition layers) |
| `version` | `Option<u32>` | Optional scene schema version |

**No Silent Drops Rule**: Every struct in `frame-scene` includes `#[serde(flatten)] pub unknown_fields: BTreeMap<String, serde_json::Value>`. `frame-tools scene-dump` traverses the entire parsed tree and reports **every single unknown/unmodeled field path** (e.g. `general.hdr`, `objects[3].alignment`) so format coverage gaps are always 100% visible!

---

## 2. Dynamic / Script-Bound Property Values (`SceneValue<T>`)

In Wallpaper Engine's `scene.json`, almost any scalar/vector/bool property (such as `alpha`, `visible`, `origin`, `scale`, `angles`, `color`) may appear in **three JSON forms**:
1. **Literal primitive**: `1.0`, `true`, `"960 540 0"`
2. **User-property binding object**: `{ "user": "my_property_name", "value": 1.0 }`
3. **SceneScript / Animation binding object**: `{ "script": "export function update(value) { ... }", "value": 1.0, "animation": { ... } }`

`frame-scene` models this with a generic `DynamicValue<T>` wrapper preserving the base `value`, optional `user` property key, optional `script` source, optional `animation` payload, and any unknown metadata keys.

---

## 3. Scene Objects (`objects[]`)

Common node fields:
- `id: u64`, `name: String`, `parent: Option<u64>`
- Transform: `origin`, `scale`, `angles`, `size`, `parallaxDepth`, `alignment`
- Visibility & color: `visible`, `alpha`, `color`, `colorBlendMode`, `brightness`
- Layer payload indicators:
  - **Image / Model layer**: `image: Option<String>` (path to `models/*.json`), `solid: Option<bool>`, `copybackground: Option<bool>`, `fullscreen: Option<bool>`, `perspective: Option<bool>`, `effects: Vec<SceneEffect>`
  - **Particle layer**: `particle: Option<String>` (path to `particles/*.json`), `instanceoverride: Option<Value>`
  - **Sound layer**: `sound: Vec<String>`, `playbackmode`, `volume`, `minvolume`, `maxvolume`
  - **Text layer**: `text: Option<DynamicValue<String>>`, `font`, `pointsize`
  - **Light layer**: `light: Option<String>`, `radius`, `intensity`

---

## 4. Materials (`materials/*.json`) & Effects (`effects[]`)

- **Model JSON** (`models/*.json`): references `material: String` (path to `materials/*.json`) plus optional `puppet: String`, `autosize: bool`, `width`, `height`.
- **Material JSON** (`materials/*.json`): contains `passes: Vec<MaterialPass>`:
  - `blending: Option<String>` (`normal`, `additive`, `translucent`, `multiply`, `screen`, ...)
  - `cullmode`, `depthtest`, `depthwrite`
  - `shader: String` (shader base name resolved under `shaders/` or WE `assets/shaders/`)
  - `textures: Vec<Option<String>>` (paths to `.tex` or `_rt_*` render targets)
  - `combos: BTreeMap<String, i64>` (shader `#define` switches)
  - `constantshadervalues: BTreeMap<String, Value>` (uniform overrides)
- **Scene Effect** (`objects[i].effects[j]`):
  - `file: String` (path to effect definition JSON, e.g., `effects/waterwaves/effect.json`)
  - `id: Option<u64>`, `name: Option<String>`, `visible: DynamicValue<bool>`
  - `passes: Vec<EffectPassOverride>` (per-pass `combos`, `constantshadervalues`, `textures`)
