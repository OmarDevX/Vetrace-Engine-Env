-- Lets specs run under plain `lua` from this folder. Under the engine's spec
-- runner (cargo test) `Modules` already exists and this does nothing.
if Modules then return end
local engine_lua = "../../vetrace_scripting_lua/lua/"
local cache = {}
Modules = {
    require = function(path)
        if cache[path] == nil then
            local file = path:sub(1, 8) == "vetrace/" and engine_lua .. path or path
            cache[path] = dofile(file)
            if cache[path] == nil then cache[path] = true end
        end
        return cache[path]
    end,
}
