//! Headless Lua tools: authoring scripts that edit a project's files.
//!
//! A tool is an ordinary Lua script run outside the game, with the same
//! project environment as specs (relative `dofile`, `loadfile` and `io.open`
//! paths resolve against the project root; `Modules.require` serves project
//! files and the built-in `vetrace/` modules) plus APIs for authoring work:
//!
//! | Global | Calls |
//! |---|---|
//! | `Tool` | `args`, `root`, `path(rel)`, `exists(path)`, `list(dir[, suffix])`, `mkdir(path)` |
//! | `Scene` | `load(path)`, `save(path, doc[, {layout="pretty"|"lines"}])` (default: keep the file's layout), `normalize(doc)` |
//! | `Json` | `decode(text)`, `encode(value[, {pretty=true}])`, `null`, `object([t])`, `array([t])` |
//! | `Uuid` | `v4()`, `v5(namespace, name)`, `URL`, `DNS` |
//! | `Wav` | `write(path, samples[, {rate=, channels=}])`, `read(path)` (16-bit PCM) |
//! | `Gltf` | `read_glb(path)` -> json, bin; `write_glb(path, json, bin)` |
//!
//! JSON keeps the difference between `{}` and `[]` and keeps `null`: decoded
//! objects and arrays carry a marker metatable, `Json.null` stands for `null`,
//! and `Json.object()` / `Json.array()` mark tables a tool builds. Unmarked
//! tables are arrays when their keys are exactly `1..n` (an empty one is an
//! array) and objects otherwise. Objects are written with sorted keys, so
//! output is deterministic.
//!
//! Run one from a shell with `vetrace-tool run <project> <script.lua> [args...]`.

use std::path::{Path, PathBuf};

use mlua::{Function, Lua, Table, Value, Variadic};
use serde_json::{Map as JsonMap, Number as JsonNumber, Value as JsonValue};

const MAX_DEPTH: usize = 256;

fn external(error: impl std::fmt::Display) -> mlua::Error {
    mlua::Error::external(error.to_string())
}

/// Marker metatables for decoded JSON objects and arrays.
#[derive(Clone)]
struct Kinds {
    object: Table,
    array: Table,
}

impl Kinds {
    fn new(lua: &Lua) -> mlua::Result<Self> {
        let object = lua.create_table()?;
        object.set("__name", "json.object")?;
        let array = lua.create_table()?;
        array.set("__name", "json.array")?;
        Ok(Self { object, array })
    }

    fn kind_of(&self, table: &Table) -> Option<bool> {
        let meta = table.metatable()?;
        if meta.to_pointer() == self.object.to_pointer() {
            Some(true)
        } else if meta.to_pointer() == self.array.to_pointer() {
            Some(false)
        } else {
            None
        }
    }

    fn to_lua(&self, lua: &Lua, value: &JsonValue, depth: usize) -> mlua::Result<Value> {
        if depth > MAX_DEPTH { return Err(external("JSON value is nested too deeply")); }
        Ok(match value {
            JsonValue::Null => Value::NULL,
            JsonValue::Bool(value) => Value::Boolean(*value),
            JsonValue::Number(number) => match number.as_i64() {
                Some(integer) => Value::Integer(integer),
                None => Value::Number(number.as_f64().unwrap_or_default()),
            },
            JsonValue::String(text) => Value::String(lua.create_string(text)?),
            JsonValue::Array(items) => {
                let table = lua.create_table_with_capacity(items.len(), 0)?;
                for (index, item) in items.iter().enumerate() {
                    table.raw_set(index + 1, self.to_lua(lua, item, depth + 1)?)?;
                }
                table.set_metatable(Some(self.array.clone()))?;
                Value::Table(table)
            }
            JsonValue::Object(map) => {
                let table = lua.create_table_with_capacity(0, map.len())?;
                for (key, item) in map {
                    table.raw_set(key.as_str(), self.to_lua(lua, item, depth + 1)?)?;
                }
                table.set_metatable(Some(self.object.clone()))?;
                Value::Table(table)
            }
        })
    }

    fn to_json(&self, value: Value, depth: usize) -> mlua::Result<JsonValue> {
        if depth > MAX_DEPTH { return Err(external("JSON value is nested too deeply (or a table refers to itself)")); }
        Ok(match value {
            Value::Nil => JsonValue::Null,
            Value::LightUserData(data) if data.0.is_null() => JsonValue::Null,
            Value::Boolean(value) => JsonValue::Bool(value),
            Value::Integer(value) => JsonValue::Number(JsonNumber::from(value)),
            Value::Number(value) => JsonNumber::from_f64(value)
                .map(JsonValue::Number)
                .ok_or_else(|| external("JSON cannot encode NaN or infinity"))?,
            Value::String(text) => JsonValue::String(text.to_str()?.to_owned()),
            Value::Table(table) => {
                let marked = self.kind_of(&table);
                let mut integer_keys = Vec::<(i64, Value)>::new();
                let mut string_keys = Vec::<(String, Value)>::new();
                for pair in table.pairs::<Value, Value>() {
                    let (key, item) = pair?;
                    match key {
                        Value::Integer(index) => integer_keys.push((index, item)),
                        Value::String(key) => string_keys.push((key.to_str()?.to_owned(), item)),
                        other => return Err(external(format!("JSON keys must be strings or integers, got {}", other.type_name()))),
                    }
                }
                integer_keys.sort_by_key(|(index, _)| *index);
                let sequence = string_keys.is_empty()
                    && integer_keys.iter().enumerate().all(|(offset, (index, _))| *index == offset as i64 + 1);
                let as_array = match marked {
                    Some(is_object) => !is_object,
                    None => sequence,
                };
                if as_array {
                    if !sequence {
                        return Err(external("a JSON array may only have keys 1..n"));
                    }
                    let mut items = Vec::with_capacity(integer_keys.len());
                    for (_, item) in integer_keys { items.push(self.to_json(item, depth + 1)?); }
                    JsonValue::Array(items)
                } else {
                    let mut map = JsonMap::new();
                    for (index, item) in integer_keys { map.insert(index.to_string(), self.to_json(item, depth + 1)?); }
                    for (key, item) in string_keys { map.insert(key, self.to_json(item, depth + 1)?); }
                    JsonValue::Object(map)
                }
            }
            other => return Err(external(format!("JSON cannot encode a Lua {}", other.type_name()))),
        })
    }
}

fn resolver(root: &Path) -> impl Fn(&str) -> PathBuf + Clone + 'static {
    let root = root.to_path_buf();
    move |path: &str| {
        let candidate = Path::new(path);
        if candidate.is_absolute() { candidate.to_path_buf() } else { root.join(candidate) }
    }
}

fn install_tool(lua: &Lua, root: &Path, args: &[String]) -> mlua::Result<()> {
    let globals = lua.globals();
    let resolve = resolver(root);
    let kinds = Kinds::new(lua)?;

    // Tool
    let tool = lua.create_table()?;
    tool.set("root", root.to_string_lossy().into_owned())?;
    tool.set("args", lua.create_sequence_from(args.iter().cloned())?)?;
    let r = resolve.clone();
    tool.set("path", lua.create_function(move |_, path: String| Ok(r(&path).to_string_lossy().into_owned()))?)?;
    let r = resolve.clone();
    tool.set("exists", lua.create_function(move |_, path: String| Ok(r(&path).exists()))?)?;
    let r = resolve.clone();
    tool.set("mkdir", lua.create_function(move |_, path: String| std::fs::create_dir_all(r(&path)).map_err(external))?)?;
    let r = resolve.clone();
    tool.set("list", lua.create_function(move |lua, (dir, suffix): (String, Option<String>)| {
        let mut names: Vec<String> = std::fs::read_dir(r(&dir))
            .map_err(|error| external(format!("cannot list {dir}: {error}")))?
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| suffix.as_deref().is_none_or(|suffix| name.ends_with(suffix)))
            .collect();
        names.sort();
        lua.create_sequence_from(names)
    })?)?;
    globals.set("Tool", tool)?;

    // Json
    let json = lua.create_table()?;
    json.set("null", Value::NULL)?;
    let k = kinds.clone();
    json.set("decode", lua.create_function(move |lua, text: mlua::String| {
        let value: JsonValue = serde_json::from_slice(&text.as_bytes()).map_err(external)?;
        k.to_lua(lua, &value, 0)
    })?)?;
    let k = kinds.clone();
    json.set("encode", lua.create_function(move |_, (value, options): (Value, Option<Table>)| {
        let value = k.to_json(value, 0)?;
        let pretty = match options { Some(options) => options.get::<Option<bool>>("pretty")?.unwrap_or(false), None => false };
        if pretty { serde_json::to_string_pretty(&value) } else { serde_json::to_string(&value) }.map_err(external)
    })?)?;
    let mark = |meta: Table| move |lua: &Lua, table: Option<Table>| -> mlua::Result<Table> {
        let table = match table { Some(table) => table, None => lua.create_table()? };
        table.set_metatable(Some(meta.clone()))?;
        Ok(table)
    };
    json.set("object", lua.create_function(mark(kinds.object.clone()))?)?;
    json.set("array", lua.create_function(mark(kinds.array.clone()))?)?;
    globals.set("Json", json)?;

    // Scene: the engine's scene model, validation and canonical writer.
    let scene = lua.create_table()?;
    let (k, r) = (kinds.clone(), resolve.clone());
    scene.set("load", lua.create_function(move |lua, path: String| {
        let document = vetrace_scene::load_scene_file(r(&path)).map_err(|error| external(format!("{error:#}")))?;
        k.to_lua(lua, &serde_json::to_value(&document).map_err(external)?, 0)
    })?)?;
    let (k, r) = (kinds.clone(), resolve.clone());
    scene.set("save", lua.create_function(move |_, (path, document, options): (String, Value, Option<Table>)| {
        let document: vetrace_scene::SceneDocument = serde_json::from_value(k.to_json(document, 0)?)
            .map_err(|error| external(format!("{path} is not a valid scene: {error}")))?;
        let file = r(&path);
        // Keep the file's current layout unless the tool asks for one.
        let layout = match options.map(|options| options.get::<Option<String>>("layout")).transpose()?.flatten().as_deref() {
            Some("pretty") => vetrace_scene::SceneLayout::Pretty,
            Some("lines") => vetrace_scene::SceneLayout::RootPerLine,
            Some(other) => return Err(external(format!("unknown scene layout '{other}' (use \"pretty\" or \"lines\")"))),
            None => vetrace_scene::SceneLayout::of_file(&file),
        };
        vetrace_scene::save_scene_file_with_layout(&file, &document, layout).map_err(|error| external(format!("{error:#}")))
    })?)?;
    let k = kinds.clone();
    scene.set("normalize", lua.create_function(move |lua, document: Value| {
        let document: vetrace_scene::SceneDocument = serde_json::from_value(k.to_json(document, 0)?)
            .map_err(|error| external(format!("not a valid scene: {error}")))?;
        k.to_lua(lua, &serde_json::to_value(&document).map_err(external)?, 0)
    })?)?;
    globals.set("Scene", scene)?;

    // Uuid
    let uuid = lua.create_table()?;
    uuid.set("URL", uuid::Uuid::NAMESPACE_URL.to_string())?;
    uuid.set("DNS", uuid::Uuid::NAMESPACE_DNS.to_string())?;
    uuid.set("v4", lua.create_function(|_, ()| Ok(uuid::Uuid::new_v4().to_string()))?)?;
    uuid.set("v5", lua.create_function(|_, (namespace, name): (String, mlua::String)| {
        let namespace = uuid::Uuid::parse_str(&namespace).map_err(external)?;
        Ok(uuid::Uuid::new_v5(&namespace, &name.as_bytes()).to_string())
    })?)?;
    globals.set("Uuid", uuid)?;

    // Wav
    let wav = lua.create_table()?;
    let r = resolve.clone();
    wav.set("write", lua.create_function(move |_, (path, samples, options): (String, Table, Option<Table>)| {
        let (rate, channels) = match &options {
            Some(options) => (
                options.get::<Option<u32>>("rate")?.unwrap_or(44_100),
                options.get::<Option<u16>>("channels")?.unwrap_or(1),
            ),
            None => (44_100, 1),
        };
        if rate == 0 || channels == 0 { return Err(external("rate and channels must be positive")); }
        let mut pcm = Vec::with_capacity(samples.raw_len());
        for sample in samples.sequence_values::<f64>() {
            let sample = sample?;
            let sample = if sample.is_finite() { sample.clamp(-1.0, 1.0) } else { 0.0 };
            pcm.push((sample * 32767.0).round() as i16);
        }
        let path = r(&path);
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(external)?; }
        std::fs::write(&path, encode_wav(&pcm, rate, channels)).map_err(external)
    })?)?;
    let r = resolve.clone();
    wav.set("read", lua.create_function(move |lua, path: String| {
        let bytes = std::fs::read(r(&path)).map_err(external)?;
        let (rate, channels, pcm) = decode_wav(&bytes).ok_or_else(|| external(format!("{path} is not 16-bit PCM WAV")))?;
        let samples = lua.create_sequence_from(pcm.into_iter().map(|sample| sample as f64 / 32767.0))?;
        let info = lua.create_table()?;
        info.set("rate", rate)?;
        info.set("channels", channels)?;
        Ok((samples, info))
    })?)?;
    globals.set("Wav", wav)?;

    // Gltf
    let gltf = lua.create_table()?;
    let (k, r) = (kinds.clone(), resolve.clone());
    gltf.set("read_glb", lua.create_function(move |lua, path: String| {
        let bytes = std::fs::read(r(&path)).map_err(|error| external(format!("cannot read {path}: {error}")))?;
        let (json, bin) = split_glb(&bytes).map_err(|error| external(format!("{path}: {error}")))?;
        let json: JsonValue = serde_json::from_slice(json).map_err(external)?;
        Ok((k.to_lua(lua, &json, 0)?, lua.create_string(bin)?))
    })?)?;
    let (k, r) = (kinds, resolve);
    gltf.set("write_glb", lua.create_function(move |_, (path, json, bin): (String, Value, mlua::String)| {
        let json = serde_json::to_vec(&k.to_json(json, 0)?).map_err(external)?;
        let path = r(&path);
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(external)?; }
        std::fs::write(&path, join_glb(&json, &bin.as_bytes())).map_err(external)
    })?)?;
    globals.set("Gltf", gltf)?;

    // Image: resize and re-encode texture bytes (for compacting model files).
    let image = lua.create_table()?;
    image.set("info", lua.create_function(|_, bytes: mlua::String| {
        let decoded = image::load_from_memory(&bytes.as_bytes()).map_err(external)?;
        Ok((decoded.width(), decoded.height(), decoded.color().has_alpha()))
    })?)?;
    image.set("resize", lua.create_function(|lua, (bytes, max_size, options): (mlua::String, u32, Option<Table>)| {
        let (format, quality) = match &options {
            Some(options) => (options.get::<Option<String>>("format")?, options.get::<Option<u8>>("quality")?),
            None => (None, None),
        };
        let decoded = image::load_from_memory(&bytes.as_bytes()).map_err(external)?;
        let max_size = max_size.max(1);
        let resized = if decoded.width() > max_size || decoded.height() > max_size {
            decoded.resize(max_size, max_size, image::imageops::FilterType::Lanczos3)
        } else {
            decoded
        };
        let mut out = std::io::Cursor::new(Vec::new());
        match format.as_deref().unwrap_or("png") {
            "png" => resized.write_to(&mut out, image::ImageFormat::Png).map_err(external)?,
            "jpeg" | "jpg" => {
                let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.unwrap_or(88).clamp(1, 100));
                resized.to_rgb8().write_with_encoder(encoder).map_err(external)?;
            }
            other => return Err(external(format!("Image.resize: unknown format {other}; use png or jpeg"))),
        }
        Ok((lua.create_string(out.into_inner())?, resized.width(), resized.height()))
    })?)?;
    globals.set("Image", image)?;
    Ok(())
}

/// 16-bit PCM WAV bytes.
pub fn encode_wav(samples: &[i16], rate: u32, channels: u16) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let block = channels * 2;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * block as u32).to_le_bytes());
    out.extend_from_slice(&block.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples { out.extend_from_slice(&sample.to_le_bytes()); }
    out
}

/// Rate, channels and samples of a 16-bit PCM WAV, skipping unknown chunks.
pub fn decode_wav(bytes: &[u8]) -> Option<(u32, u16, Vec<i16>)> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" { return None; }
    let (mut at, mut format) = (12, None);
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let body = bytes.get(at + 8..at + 8 + len)?;
        if id == b"fmt " && len >= 16 {
            let tag = u16::from_le_bytes([body[0], body[1]]);
            let channels = u16::from_le_bytes([body[2], body[3]]);
            let rate = u32::from_le_bytes(body[4..8].try_into().ok()?);
            let bits = u16::from_le_bytes([body[14], body[15]]);
            if tag != 1 || bits != 16 { return None; }
            format = Some((rate, channels));
        } else if id == b"data" {
            let (rate, channels) = format?;
            let samples = body.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect();
            return Some((rate, channels, samples));
        }
        at += 8 + len + (len & 1);
    }
    None
}

/// The JSON and BIN chunks of a binary glTF.
pub fn split_glb(bytes: &[u8]) -> Result<(&[u8], &[u8]), String> {
    let word = |at: usize| -> Result<u32, String> {
        bytes.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).ok_or_else(|| "truncated GLB".to_owned())
    };
    if bytes.get(0..4) != Some(b"glTF") { return Err("not a GLB file".into()); }
    if word(4)? != 2 { return Err("only glTF 2.0 GLB is supported".into()); }
    let mut at = 12;
    let (mut json, mut bin) = (None, &[][..]);
    while at + 8 <= bytes.len() {
        let len = word(at)? as usize;
        let kind = bytes.get(at + 4..at + 8).ok_or("truncated GLB")?;
        let body = bytes.get(at + 8..at + 8 + len).ok_or("truncated GLB chunk")?;
        match kind {
            b"JSON" => json = Some(body),
            b"BIN\0" => bin = body,
            _ => {}
        }
        at += 8 + len;
    }
    Ok((json.ok_or("GLB has no JSON chunk")?, bin))
}

/// A binary glTF from JSON and BIN payloads, padded as the spec requires.
pub fn join_glb(json: &[u8], bin: &[u8]) -> Vec<u8> {
    let json_len = json.len().div_ceil(4) * 4;
    let bin_len = bin.len().div_ceil(4) * 4;
    let total = 12 + 8 + json_len + if bin.is_empty() { 0 } else { 8 + bin_len };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_len as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(json);
    out.resize(20 + json_len, b' ');
    if !bin.is_empty() {
        out.extend_from_slice(&(bin_len as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(bin);
        out.resize(total, 0);
    }
    out
}

/// Run `script` as a tool with `root` as the project folder. `print` writes
/// to stdout. Returns the error that stopped the script, if any.
pub fn run(root: &Path, script: &Path, args: &[String]) -> Result<(), String> {
    let lua = Lua::new();
    let result = (|| -> mlua::Result<()> {
        crate::spec::install(&lua, root)?;
        install_tool(&lua, root, args)?;
        let path = if script.is_absolute() { script.to_path_buf() } else { root.join(script) };
        let source = std::fs::read_to_string(&path)
            .map_err(|error| external(format!("cannot read {}: {error}", path.display())))?;
        let name = script.to_string_lossy();
        let chunk: Function = lua.load(&source).set_name(format!("@{name}")).into_function()?;
        chunk.call::<Variadic<Value>>(())?;
        Ok(())
    })();
    result.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vetrace-tool-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run_source(root: &Path, source: &str) -> Result<(), String> {
        std::fs::write(root.join("tool.lua"), source).unwrap();
        run(root, Path::new("tool.lua"), &["one".into(), "two".into()])
    }

    #[test]
    fn json_keeps_objects_arrays_and_null() {
        let root = temp("json");
        run_source(&root, r#"
            local value = Json.decode('{"a":{},"b":[],"c":null,"d":[1,null,3],"e":1.5,"f":2}')
            assert(Json.encode(value) == '{"a":{},"b":[],"c":null,"d":[1,null,3],"e":1.5,"f":2}', Json.encode(value))
            assert(Json.encode({}) == "[]" and Json.encode(Json.object()) == "{}")
            assert(Json.encode({ z = 1, a = Json.null }) == '{"a":null,"z":1}', "sorted keys")
            assert(Json.encode({ 1, 2 }, { pretty = true }) == "[\n  1,\n  2\n]")
            assert(not pcall(Json.encode, Json.array({ x = 1 })))
            assert(Tool.args[2] == "two" and Tool.exists("tool.lua") and Tool.list(".", ".lua")[1] == "tool.lua")
        "#).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn uuid_wav_and_glb_round_trip() {
        let root = temp("io");
        run_source(&root, r#"
            -- Same as Python's uuid5(NAMESPACE_URL, "vetrace/test").
            assert(Uuid.v5(Uuid.URL, "vetrace/test") == "2a730b8d-4a3a-5ba5-b633-e0775555b6c8", Uuid.v5(Uuid.URL, "vetrace/test"))
            assert(#Uuid.v4() == 36)
            Wav.write("out/tone.wav", { 0, 0.5, -1, 2 }, { rate = 8000 })
            local samples, info = Wav.read("out/tone.wav")
            assert(info.rate == 8000 and info.channels == 1 and #samples == 4 and samples[4] == 1 and samples[3] == -1)
            Gltf.write_glb("out/x.glb", { asset = { version = "2.0" }, buffers = { { byteLength = 3 } } }, "abc")
            local json, bin = Gltf.read_glb("out/x.glb")
            assert(json.asset.version == "2.0" and bin:sub(1, 3) == "abc" and #bin == 4)
        "#).unwrap();
        let bytes = std::fs::read(root.join("out/x.glb")).unwrap();
        assert_eq!(bytes.len() % 4, 0);
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize, bytes.len());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scene_edit_module_replaces_in_place() {
        let root = temp("edit");
        run_source(&root, r#"
            local Edit = Modules.require("vetrace/tools/scene.lua")
            local doc = { version = 1, name = "E", roots = {
                Edit.node("a", "Keep A"), Edit.node("b", "Lamp 1"), Edit.node("c", "Keep C") } }
            -- Existing matches are replaced where the first one was.
            assert(Edit.replace_roots(doc, Edit.named("Lamp "), { Edit.node("d", "Lamp 1"), Edit.node("e", "Lamp 2") }, "start") == 1)
            local names = {}
            for i, node in ipairs(doc.roots) do names[i] = node.name end
            assert(table.concat(names, ",") == "Keep A,Lamp 1,Lamp 2,Keep C", table.concat(names, ","))
            -- New ones go to the start or the end.
            Edit.replace_roots(doc, Edit.named("Flag"), { Edit.node("f", "Flag") }, "start")
            Edit.replace_roots(doc, Edit.named("Tail"), { Edit.node("g", "Tail") })
            assert(doc.roots[1].name == "Flag" and doc.roots[#doc.roots].name == "Tail")
            -- Components are edited in place; nil data is JSON null.
            local node = Edit.find(doc, "Lamp 2")
            Edit.set_component(node, "light", { range = 3 })
            Edit.set_component(node, "marker", nil)
            Edit.set_component(node, "light", { range = 5 })
            assert(#node.components == 2 and node.components[1].data.range == 5 and node.components[2].data == Json.null)
            assert(Edit.yaw(0)[4] == 1 and Edit.copy(Json.object()) ~= nil and Json.encode(Edit.copy(Json.object())) == "{}")
            Scene.save("e.vscene", doc)
            assert(Scene.load("e.vscene").roots[4].components[2].data == Json.null)
        "#).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scenes_load_edit_and_save_through_the_engine() {
        let root = temp("scene");
        std::fs::write(root.join("a.vscene"), r#"{"version":1,"name":"A","roots":[
            {"id":"x","name":"X","transform":{"translation":[0,0,0],"rotation":[0,0,0,1],"scale":[1,1,1]},
             "components":[{"type":"vetrace.ui.screen_space","data":null},{"type":"t","data":{}}],"children":[]}
        ],"resources":{"source_files":[]}}"#).unwrap();
        run_source(&root, r#"
            local doc = Scene.load("a.vscene")
            doc.roots[1].name = "Renamed"
            Scene.save("a.vscene", doc)
            local again = Scene.load("a.vscene")
            assert(again.roots[1].name == "Renamed")
            assert(again.roots[1].components[1].data == Json.null)
            assert(Json.encode(again.roots[1].components[2].data) == "{}")
            assert(not pcall(Scene.save, "b.vscene", { version = 1 }), "invalid scenes are refused")
            local f = io.open("a.vscene"); local first = f:read("l"); f:close()
            assert(first:sub(-9) == '"roots":[', "kept the one-root-per-line layout: " .. first)
            Scene.save("c.vscene", again)
            f = io.open("c.vscene"); assert(f:read("l") == "{"); f:close()
        "#).unwrap();
        assert!(!root.join("b.vscene").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
