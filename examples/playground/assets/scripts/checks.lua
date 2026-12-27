-- The playground's own tests. Each booth lists things that have to come true, and one
-- that has not after a while is broken.
local Checks = { list = {}, limit = 25 }

-- `test(time)` returns true once it is so.
function Checks.add(booth, name, test)
    table.insert(Checks.list, { booth = booth, name = name, test = test, state = "waiting" })
end

local function save()
    local out = {}
    for _, check in ipairs(Checks.list) do
        out[#out + 1] = { booth = check.booth, name = check.name, state = check.state, detail = check.detail }
    end
    pcall(Storage.write_json, "checks.json", { done = Checks.done(), checks = out })
end

function Checks.update(time)
    local changed = false
    for _, check in ipairs(Checks.list) do
        if check.state == "waiting" then
            local ok, result, detail = pcall(check.test, time)
            if ok and result == true then
                check.state, changed = "passed", true
            elseif not ok or time > Checks.limit then
                check.state, changed = "failed", true
                check.detail = not ok and tostring(result) or detail
                Debug.warn(("Playground: %s, \"%s\" failed. %s"):format(check.booth, check.name, check.detail or ""))
            end
        end
    end
    if changed then save() end
end

function Checks.count(state)
    local count = 0
    for _, check in ipairs(Checks.list) do if check.state == state then count = count + 1 end end
    return count
end

function Checks.done() return Checks.count("waiting") == 0 end

function Checks.summary()
    local failed = {}
    for _, check in ipairs(Checks.list) do
        if check.state == "failed" then failed[#failed + 1] = check.booth .. ": " .. check.name end
    end
    local text = ("%d of %d checks passed"):format(Checks.count("passed"), #Checks.list)
    if #failed > 0 then return text .. ". Broken: " .. table.concat(failed, ", ") end
    return text .. (Checks.done() and ". Everything works." or ", still checking")
end

return Checks
