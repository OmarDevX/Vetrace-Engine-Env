-- Vetrace standard library: value checks for untrusted input (network
-- messages, save files). Every function returns a boolean and never errors.
--
--   local Check = Modules.require("vetrace/check.lua")
--   if Check.integer(msg.target, 1, seats) then ... end
local Check = {}

function Check.finite(n)
    return type(n) == "number" and n == n and n ~= math.huge and n ~= -math.huge
end

-- finite, and within [low, high] when given.
function Check.number(n, low, high)
    return Check.finite(n) and (low == nil or n >= low) and (high == nil or n <= high)
end

function Check.integer(n, low, high)
    return Check.number(n, low, high) and n == math.floor(n)
end

-- A string of min..max bytes. `pattern`, if given, is a Lua pattern that
-- every character must match, e.g. "[%w_]" or "[ -~]" (printable ASCII).
function Check.text(s, min, max, pattern)
    if type(s) ~= "string" or #s < (min or 0) or #s > (max or math.huge) then return false end
    return pattern == nil or not s:find("[^" .. pattern:gsub("^%[(.*)%]$", "%1") .. "]")
end

-- A lowercase identifier such as a map or item id: [a-z][a-z0-9_]*.
function Check.id(s, max)
    return type(s) == "string" and #s >= 1 and #s <= (max or 32) and s:match("^[a-z][a-z0-9_]*$") ~= nil
end

function Check.one_of(value, set)
    return value ~= nil and set[value] == true
end

-- A table whose keys are exactly 1..n (n <= max).
function Check.list(t, max)
    if type(t) ~= "table" then return false end
    local n = #t
    if max and n > max then return false end
    local count = 0
    for _ in pairs(t) do count = count + 1 end
    return count == n
end

return Check
