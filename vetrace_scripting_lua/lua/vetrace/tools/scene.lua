-- Vetrace standard library: scene editing helpers for headless tools.
--
--   local Edit = Modules.require("vetrace/tools/scene.lua")
--   local doc = Scene.load("assets/scenes/arena.vscene")
--   Edit.replace_roots(doc, Edit.named("Lamp "), { Edit.node(id, "Lamp 1", {...}) })
--   Scene.save("assets/scenes/arena.vscene", doc)
--
-- Needs the tool globals (`Json`, `Scene`), so it runs under `vetrace-tool`,
-- not inside a game. Re-running a tool should leave the scene unchanged:
-- replace_roots and set_component edit in place when the actor or component
-- is already there.
local Edit = {}

local IDENTITY = { 0, 0, 0, 1 }

-- A scene node. opts: translation, rotation, scale, components, children.
function Edit.node(id, name, opts)
    opts = opts or {}
    return {
        id = id,
        name = name,
        transform = {
            translation = opts.translation or { 0, 0, 0 },
            rotation = opts.rotation or IDENTITY,
            scale = opts.scale or { 1, 1, 1 },
        },
        components = Json.array(opts.components or {}),
        children = Json.array(opts.children or {}),
    }
end

-- A component; `data` may be nil (written as JSON null).
function Edit.component(kind, data)
    return { type = kind, data = data == nil and Json.null or data }
end

-- Rotation about +Y by `yaw` radians, as a quaternion.
function Edit.yaw(yaw)
    return { 0, math.sin(yaw / 2), 0, math.cos(yaw / 2) }
end

-- A predicate matching nodes whose name starts with any of the prefixes.
function Edit.named(...)
    local prefixes = { ... }
    return function(node)
        for _, prefix in ipairs(prefixes) do
            if node.name:sub(1, #prefix) == prefix then return true end
        end
        return false
    end
end

-- Remove the roots `match` accepts and put `nodes` where the first of them
-- was, or at `where` ("start" or "end", default "end") if none matched.
-- Returns how many roots were replaced.
function Edit.replace_roots(doc, match, nodes, where)
    local kept, at, removed = {}, nil, 0
    for _, node in ipairs(doc.roots) do
        if match(node) then
            removed = removed + 1
            at = at or #kept + 1
        else
            kept[#kept + 1] = node
        end
    end
    at = at or (where == "start" and 1 or #kept + 1)
    for offset, node in ipairs(nodes) do table.insert(kept, at + offset - 1, node) end
    doc.roots = Json.array(kept)
    return removed
end

-- Visit every node depth-first: fn(node, parent). Stops early if fn returns true.
function Edit.walk(doc, fn)
    local function visit(list, parent)
        for _, node in ipairs(list) do
            if fn(node, parent) or visit(node.children or {}, node) then return true end
        end
        return false
    end
    return visit(doc.roots, nil)
end

-- First node with exactly this name, or nil.
function Edit.find(doc, name)
    local found
    Edit.walk(doc, function(node)
        if node.name == name then found = node; return true end
    end)
    return found
end

-- The node's first component of `kind`, or nil.
function Edit.get_component(node, kind)
    for _, component in ipairs(node.components) do
        if component.type == kind then return component end
    end
end

-- Set the data of the node's `kind` component, in place if it exists,
-- appended otherwise. Returns the component.
function Edit.set_component(node, kind, data)
    local component = Edit.get_component(node, kind)
    if component then
        component.data = data == nil and Json.null or data
    else
        component = Edit.component(kind, data)
        node.components[#node.components + 1] = component
    end
    return component
end

-- Copy `values` into a table (shallow), e.g. a component's data.
function Edit.assign(target, values)
    for key, value in pairs(values) do target[key] = value end
    return target
end

-- Deep copy, keeping JSON object/array markers.
function Edit.copy(value)
    if type(value) ~= "table" then return value end
    local out = {}
    for key, item in pairs(value) do out[key] = Edit.copy(item) end
    return setmetatable(out, getmetatable(value))
end

return Edit
