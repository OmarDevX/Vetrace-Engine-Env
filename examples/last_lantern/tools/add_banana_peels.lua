-- Add the original three-strip banana peels, hidden until the host exposes a trap.
--   vetrace-tool run examples/last_lantern tools/add_banana_peels.lua
local Edit = Modules.require("vetrace/tools/scene.lua")

local function actor(name, xyz, rotation, components, children)
    return Edit.node(Uuid.v5(Uuid.URL, "vetrace/last-lantern/" .. name), name, {
        translation = xyz, rotation = rotation, components = components, children = children,
    })
end

local function part(name, x, y, z, size, yaw, color)
    return actor(name, { x, y, z }, Edit.yaw(yaw), {
        Edit.component("vetrace.render.primitive", { kind = "cube", size = size, visible = true }),
        Edit.component("vetrace.render.material", { base_color = color, roughness = .8, metallic = 0, alpha = 1 }),
    })
end

local function peel(index)
    local name = "Banana peel " .. index
    local cells = { part(name .. " stem", 0, .061, 0, { .047, .122, .047 }, -.3, { .41, .23, .058 }) }
    local lengths, radii, heights, widths = { .081, .12, .057 }, { .056, .143, .225 }, { .038, .024, .022 }, { .074, .061, .039 }
    for arm = 0, 2 do
        local yaw = .47 + arm * 2 * math.pi / 3
        for step = 0, 2 do
            local bend = yaw + .31 * step
            local radius = radii[step + 1]
            cells[#cells + 1] = part(string.format("%s strip %d-%d", name, arm, step),
                math.sin(bend) * radius, heights[step + 1], math.cos(bend) * radius,
                { widths[step + 1], .024, lengths[step + 1] }, bend, { .96, .7 + step * .041, .066 })
        end
    end
    return actor(name, { 0, -45, 0 }, nil, nil, cells)
end

local peels = {}
for i = 1, 4 do peels[i] = peel(i) end
for _, file in ipairs(Tool.list("assets/scenes", ".vscene")) do
    local path = "assets/scenes/" .. file
    local doc = Scene.load(path)
    Edit.replace_roots(doc, Edit.named("Banana peel "), peels, "start")
    Scene.save(path, doc)
end
print("banana peels added")
