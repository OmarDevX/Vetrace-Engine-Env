-- Main menu: a title rail with navigation and a content card for sub-screens.
--
-- Menu.view builds a plain description of what to show from the menu state
-- and a context of game settings; Menu.act turns a chosen action into menu
-- state changes and returns an effect for the game to carry out. Both are
-- engine-free, so specs drive them directly. Menu.mount/draw/poll bind the
-- description to the authored "Menu ..." widgets (tools/add_main_menu.lua).
local Menu = { CELLS = 20, COLUMNS = 5, NAV = 7 }

local NAV = {
    { id = "play", text = "Play" },
    { id = "practice", text = "Practice a role" },
    { id = "host", text = "Host LAN game" },
    { id = "join", text = "Join LAN game" },
    { id = "loadout", text = "Loadout" },
    { id = "shop", text = "Perk shop" },
    { id = "rules", text = "Match rules" },
}
Menu.NAV_ITEMS = NAV

-- Short role briefs for roles whose in-match help lives elsewhere.
local BRIEFS = {
    Bodyguard = "You see the guest you guard and intercept one qualifying strike on them.",
    Harbinger = "During discussion, select a guest, cycle role guesses with Q and submit one with E.",
    Mirage = "Aim at a guest and press E to haunt them. Terror distorts what they hear and see.",
    Poisoner = "Press E to plant a flask, then E again to set off a poison cloud. Two charges.",
    Saboteur = "Lock doors, lockers and closets at night. Door locks feed Veil corruption.",
    Janitor = "Unlock what the Saboteur locked and clean up peels and poison clouds.",
}

local function role_name(role) return role == "Town" and "Civilian" or role end

-- Every playable role, in menu order.
function Menu.roles(rules)
    local out = {}
    for _, list in ipairs({ rules.roles, { "Tracker" }, rules.advanced_roles, rules.realm_roles, rules.extra_roles }) do
        for _, role in ipairs(list) do out[#out + 1] = role end
    end
    return out
end

function Menu.new()
    return { screen = "home", focus = 1, picked = nil, notice = nil, address = "", problem = nil }
end

-- Break text into at most `lines` lines of about `width` characters.
function Menu.wrap(text, width, lines)
    local out, line = {}, ""
    for word in tostring(text or ""):gmatch("%S+") do
        if line ~= "" and #line + 1 + #word > width then
            out[#out + 1] = line
            line = word
        else
            line = line == "" and word or (line .. " " .. word)
        end
    end
    if line ~= "" then out[#out + 1] = line end
    while #out > lines do
        out[lines] = out[lines] .. " " .. table.remove(out)
    end
    return out
end

local function on_off(set, id) return set ~= nil and set[id] == true end

-- Room size after a Fewer/More press, kept between 6 and max seats.
function Menu.room_size(current, delta, max)
    return math.max(6, math.min(max, (current or 6) + (delta or 0)))
end

local function status_line(ctx)
    local parts = { (ctx.room_size or 6) .. " SEATS", ctx.trial_mode == false and "STANDARD" or "TRIALS" }
    local count = 0
    for _, mod in ipairs(ctx.modifiers and ctx.modifiers.catalog or {}) do
        if on_off(ctx.modifier_set, mod.id) then count = count + 1 end
    end
    parts[#parts + 1] = count == 0 and "NO MODIFIERS" or (count == 1 and "1 MODIFIER" or (count .. " MODIFIERS"))
    return table.concat(parts, "   /   ")
end

local function profile_line(ctx)
    if not ctx.profile then return "" end
    return ctx.profile.credits .. " CREDITS   /   DAILY STREAK " .. (ctx.profile.streak or 0)
end

-- Seats and mode, shared by Match rules and Host LAN.
local function room_cells(ctx, cells)
    local n, max = ctx.room_size or 6, ctx.rules.MAX_SEATS
    cells[1] = { text = "Fewer seats", enabled = n > 6, action = { "seats", -1 },
        detail = { "Room size", "Bots fill every seat a person doesn't take." } }
    cells[2] = { text = n .. " seats", enabled = false }
    cells[3] = { text = "More seats", enabled = n < max, action = { "seats", 1 },
        detail = { "Room size", "Up to " .. max .. " seats. Larger rooms deal more Mafia and special roles." } }
    local trials = ctx.trial_mode ~= false
    cells[4] = { text = trials and "Trials" or "Standard", enabled = true, selected = trials, action = { "trials" },
        detail = { trials and "Trials: the top nominee stands trial" or "Standard: the most votes are out",
            trials and "Guests vote guilty or spare. After a Mafia attack the town can't skip."
                or "Switch to trials for a nomination round and a guilty-or-spare verdict." } }
end

local SCREENS = {}

function SCREENS.practice(m, ctx, card)
    card.kicker, card.title = "PRACTICE", "Choose a role"
    card.body = { "Play one offline round as any role, with bots in the other seats.",
        "Town roles are teal, Mafia red, Veil violet and neutral roles gold." }
    for i, role in ipairs(Menu.roles(ctx.rules)) do
        local faction = ctx.rules.faction(role)
        local help = ctx.rules.role_help[role] or BRIEFS[role] or ""
        card.cells[i] = { text = role_name(role), enabled = true, tone = faction, selected = m.picked == role,
            action = { "pick", role }, detail = { role_name(role) .. "   /   " .. faction .. (faction == "Neutral" and " role" or " faction"), table.unpack(Menu.wrap(help, 92, 2)) } }
    end
    if m.picked then
        local cell = card.cells[1]
        for _, c in ipairs(card.cells) do if c.selected then cell = c end end
        card.detail = cell.detail
    else
        card.detail = { "Pick a role to read its brief.", "Or deal a random role, as in a real match." }
    end
    card.alt = { text = "Random role", action = { "play" } }
    card.confirm = { text = m.picked and ("Play as " .. role_name(m.picked)) or "Pick a role",
        enabled = m.picked ~= nil, action = { "practice", m.picked } }
end

function SCREENS.loadout(_, ctx, card)
    card.kicker, card.title = "LOADOUT", "Perks"
    card.body = { "Equip one perk per faction. The one matching your dealt role is active.",
        "Rows: Town, Mafia, Veil. Locked perks are sold in the perk shop." }
    local P, perks, profile = ctx.progress, ctx.perks, ctx.profile
    for row, faction in ipairs(perks.FACTIONS) do
        for column, perk in ipairs(perks.choices(faction)) do
            local owned = P.owns(profile, perk.id)
            card.cells[(row - 1) * Menu.COLUMNS + column] = {
                text = perk.name .. (owned and "" or ("  " .. P.price(perk.id) .. "c")),
                enabled = owned, tone = faction, selected = ctx.loadout[faction] == perk.id,
                action = { "equip", faction, perk.id },
                detail = { perk.name .. "   /   " .. faction .. (owned and "" or "   /   in the shop"),
                    table.unpack(Menu.wrap(perk.text, 92, 2)) },
            }
        end
    end
    local equipped = {}
    for _, faction in ipairs(perks.FACTIONS) do
        local perk = perks.get(ctx.loadout[faction])
        equipped[#equipped + 1] = faction .. ": " .. (perk and perk.name or "none")
    end
    card.detail = { "Equipped", table.concat(equipped, "   /   "), "Hover a perk to read it." }
end

function SCREENS.shop(m, ctx, card)
    local P, perks, profile, day = ctx.progress, ctx.perks, ctx.profile, ctx.today
    local offers = P.shop(perks, day)
    card.kicker, card.title = "PERK SHOP", "Today's offers"
    card.body = { day and "New offers every UTC day. Bought perks join your loadout."
            or "The engine clock isn't available, so offers and the daily reward don't reset.",
        "Credits " .. profile.credits .. "   /   Daily streak " .. (profile.streak or 0)
            .. "   /   Earn credits by finishing matches." }
    for i, id in ipairs(offers) do
        local perk = perks.get(id)
        card.cells[i] = { text = perk.name .. "  " .. (P.owns(profile, id) and "owned" or (P.price(id) .. "c")),
            enabled = true, tone = perk.factions.Town and "Town" or perk.factions.Mafia and "Mafia" or "Veil",
            selected = m.picked == i, action = { "pick", i } }
    end
    local amount = P.can_claim(profile, day) and P.daily_amount(profile, day)
    card.cells[#offers + 1] = { text = amount and ("Daily  +" .. amount .. "c") or "Daily claimed",
        enabled = amount ~= nil and amount ~= false, action = { "claim" },
        detail = { "Daily reward", "Claim once a day. Coming back on consecutive days grows the reward." } }
    local id = type(m.picked) == "number" and offers[m.picked]
    local perk = id and perks.get(id)
    if perk then
        local factions = {}
        for _, faction in ipairs(perks.FACTIONS) do
            if perk.factions[faction] then factions[#factions + 1] = faction end
        end
        local wrapped = Menu.wrap(perk.text, 92, 1)
        card.detail = { perk.name .. "   /   " .. table.concat(factions, ", "), wrapped[1] or "", m.notice or "" }
        local owned = P.owns(profile, id)
        card.confirm = { text = owned and "Owned" or ("Buy for " .. P.price(id) .. "c"),
            enabled = not owned and profile.credits >= P.price(id), action = { "buy", id } }
    else
        card.detail = { "Pick an offer to read it.", "", m.notice or "" }
        card.confirm = { text = "Pick an offer", enabled = false }
    end
end

function SCREENS.rules(_, ctx, card)
    card.kicker, card.title = "MATCH RULES", "House rules"
    card.body = { "Used for offline rounds and the LAN lobbies you host.",
        "Top row: room size and vote style. Second row: optional modifiers." }
    room_cells(ctx, card.cells)
    for i, mod in ipairs(ctx.modifiers.catalog) do
        local on = on_off(ctx.modifier_set, mod.id)
        card.cells[Menu.COLUMNS + i] = { text = mod.name, enabled = true, selected = on, action = { "modifier", mod.id },
            detail = { mod.name .. (on and "   /   on" or "   /   off"), table.unpack(Menu.wrap(mod.text, 92, 2)) } }
    end
    card.detail = { "Hover an option to read it.", "Highlighted options are on." }
end

local function lan(m, ctx, card, host)
    card.kicker = "LAN   /   TRUSTED LOCAL NETWORK ONLY"
    card.title = host and "Host a LAN game" or "Join a LAN game"
    card.body = host and { "Type this PC's private IPv4 address and a port, or leave it empty for the default.",
            "127.0.0.1 only reaches this PC. Others join with the address you type here." }
        or { "Type the address shown in the host's lobby, then connect.", "IPv4 addresses only, for example 192.168.1.25:28842." }
    if host then room_cells(ctx, card.cells) end
    card.field = m.address ~= "" and (m.address .. "|") or "127.0.0.1:28842   (default)"
    card.field_empty = m.address == ""
    card.detail = { m.problem or (host and "Seats and vote style come from the top row." or ""), "", "" }
    card.confirm = { text = host and "Open lobby" or "Connect", enabled = true, action = { "lan", host and "host" or "join" } }
end
function SCREENS.host(m, ctx, card) lan(m, ctx, card, true) end
function SCREENS.join(m, ctx, card) lan(m, ctx, card, false) end

function Menu.view(m, ctx)
    local view = { nav = {}, status = status_line(ctx), profile = profile_line(ctx),
        sound = ctx.muted and "Sound: off" or "Sound: on",
        graphics = ctx.graphics_baseline and "Performance mode" or "Quality mode",
        version = "MAP  " .. string.upper(ctx.map_label or "") .. "   /   V" .. (ctx.version or "") }
    for i, item in ipairs(NAV) do
        view.nav[i] = { text = item.text, selected = m.screen == item.id, focused = m.screen == "home" and m.focus == i,
            action = { "open", item.id } }
    end
    if m.screen ~= "home" then
        local card = { cells = {}, back = { text = "Back", action = { "home" } } }
        SCREENS[m.screen](m, ctx, card)
        view.card = card
    end
    return view
end

-- Apply an action. Returns an effect table for the game, or nil.
function Menu.act(m, action)
    if not action then return nil end
    local kind = action[1]
    if kind == "open" then
        local id = action[2]
        for i, item in ipairs(NAV) do if item.id == id then m.focus = i end end
        if id == "play" then return { "play" } end
        m.screen, m.picked, m.notice, m.problem = id, nil, nil, nil
        return nil
    elseif kind == "home" then
        m.screen, m.picked, m.notice, m.problem = "home", nil, nil, nil
        return nil
    elseif kind == "pick" then
        m.picked, m.notice = action[2], nil
        return nil
    elseif kind == "lan" then
        return { "lan", action[2], m.address }
    end
    -- Everything else changes game settings: let the game apply it.
    return action
end

-- Typing into the LAN address field.
function Menu.type(m, typed, backspace)
    if m.screen ~= "host" and m.screen ~= "join" then return false end
    local changed = false
    typed = tostring(typed or ""):gsub("[^%d%.:]", "")
    if typed ~= "" then m.address = (m.address .. typed):sub(1, 21); changed = true end
    if backspace and #m.address > 0 then m.address = m.address:sub(1, -2); changed = true end
    if changed then m.problem = nil end
    return changed
end

-- Keyboard: arrows move the home focus, Enter opens it, Escape goes back.
function Menu.key(m, key)
    if key == "Escape" then
        if m.screen ~= "home" then return Menu.act(m, { "home" }) end
        return nil
    end
    if m.screen == "home" then
        if key == "ArrowDown" or key == "S" then m.focus = m.focus % #NAV + 1
        elseif key == "ArrowUp" or key == "W" then m.focus = (m.focus - 2) % #NAV + 1
        elseif key == "Enter" then return Menu.act(m, { "open", NAV[m.focus].id }) end
    end
    return nil
end

-- View binding --------------------------------------------------------------

local CREAM, AMBER, MUTED, DIM = { .95, .91, .83 }, { .96, .68, .33 }, { .66, .72, .74 }, { .40, .44, .47 }
local EDGE = { .30, .36, .40 }
local FILL, FOCUS, GOLD = { .09, .12, .15 }, { .16, .19, .22 }, { .55, .32, .14 }
local TONES = {
    Town = { .08, .21, .23 }, Mafia = { .27, .09, .09 }, Veil = { .19, .11, .28 }, Neutral = { .26, .20, .07 },
}

function Menu.mount(Widgets)
    local w = { nav = {}, cells = {}, detail = {}, body = {} }
    local panel = function(name, alpha) return Widgets.find(name, { alpha = alpha }) end
    w.rail, w.rail_edge = panel("Menu rail", .94), panel("Menu rail edge", .9)
    w.card, w.card_edge = panel("Menu card", 1), panel("Menu card edge", .9)
    w.field = panel("Menu field", .95)
    for _, name in ipairs({ "kicker", "title 1", "title 2", "tagline", "version", "status", "profile",
        "card kicker", "card title", "field label", "field text" }) do
        w[name] = Widgets.find("Menu " .. name)
    end
    w.body[1], w.body[2] = Widgets.find("Menu card body 1"), Widgets.find("Menu card body 2")
    for i = 1, 3 do w.detail[i] = Widgets.find("Menu detail " .. i) end
    for i = 1, Menu.NAV do w.nav[i] = Widgets.find("Menu nav " .. i) end
    for i = 1, Menu.CELLS do w.cells[i] = Widgets.find("Menu cell " .. i) end
    w.sound, w.graphics = Widgets.find("Menu sound"), Widgets.find("Menu graphics")
    w.back, w.alt, w.confirm = Widgets.find("Menu back"), Widgets.find("Menu alt"),
        Widgets.find("Menu confirm", { border_alpha = .8 })
    w.kicker:set_text("A SOCIAL DEDUCTION PLAYTEST")
    w["title 1"]:set_text("LAST")
    w["title 2"]:set_text("LANTERN")
    w.tagline:set_text("Someone at this table is lying. Find them before dawn.")
    return w
end

local function style_button(button, spec, tone)
    button:set_text(spec.text)
    button:set_enabled(spec.enabled ~= false)
    local fill = (spec.focused and FOCUS) or TONES[tone] or FILL
    if spec.selected then button:set_border(AMBER, 1) else button:set_border(EDGE, spec.focused and .9 or .5) end
    button:set_fill(fill)
    button:set_ink(spec.enabled == false and DIM or (spec.selected and AMBER or CREAM))
    button:show(true)
end

-- Show the menu described by `view`, or hide everything when view is nil.
-- Returns the index of the hovered cell, if any.
function Menu.draw(w, view)
    local shown = view ~= nil
    for _, key in ipairs({ "rail", "rail_edge", "kicker", "title 1", "title 2", "tagline", "version", "status", "profile" }) do
        w[key]:show(shown)
    end
    w.sound:show(shown); w.graphics:show(shown)
    for i = 1, Menu.NAV do
        if shown then style_button(w.nav[i], view.nav[i]) else w.nav[i]:show(false) end
    end
    local card = shown and view.card
    for _, key in ipairs({ "card", "card_edge", "card kicker", "card title" }) do w[key]:show(card ~= nil and card ~= false) end
    if not shown then
        for _, list in ipairs({ w.cells, w.detail, w.body }) do for _, widget in ipairs(list) do widget:show(false) end end
        for _, key in ipairs({ "field", "field label", "field text", "back", "alt", "confirm" }) do w[key]:show(false) end
        return nil
    end
    w.version:set_text(view.version)
    w.status:set_text(view.status)
    w.profile:set_text(view.profile)
    w.sound:set_text(view.sound); w.sound:set_fill(FILL); w.sound:set_ink(MUTED)
    w.graphics:set_text(view.graphics); w.graphics:set_fill(FILL); w.graphics:set_ink(MUTED)
    local hovered
    if card then
        w["card kicker"]:set_text(card.kicker)
        w["card title"]:set_text(card.title)
        for i = 1, 2 do w.body[i]:set_text(card.body[i] or ""):show(true) end
        for i = 1, Menu.CELLS do
            local cell = card.cells[i]
            if cell then
                style_button(w.cells[i], cell, cell.tone)
                if cell.detail and w.cells[i]:hovered() then hovered = i end
            else w.cells[i]:show(false) end
        end
        local detail = hovered and card.cells[hovered].detail or card.detail or {}
        for i = 1, 3 do w.detail[i]:set_text(detail[i] or ""):show(true) end
        w.field:show(card.field ~= nil)
        w["field label"]:set_text("ADDRESS   /   TYPE DIGITS, DOTS AND A COLON"):show(card.field ~= nil)
        w["field text"]:set_text(card.field or ""):set_ink(card.field_empty and DIM or CREAM):show(card.field ~= nil)
        style_button(w.back, card.back)
        if card.alt then style_button(w.alt, card.alt) else w.alt:show(false) end
        if card.confirm then
            style_button(w.confirm, card.confirm)
            w.confirm:set_fill(card.confirm.enabled == false and FILL or GOLD)
            w.confirm:set_border(card.confirm.enabled == false and EDGE or AMBER, .8)
        else w.confirm:show(false) end
    else
        for _, list in ipairs({ w.cells, w.detail, w.body }) do for _, widget in ipairs(list) do widget:show(false) end end
        for _, key in ipairs({ "field", "field label", "field text", "back", "alt", "confirm" }) do w[key]:show(false) end
    end
    return hovered
end

-- The action of whatever was clicked this frame, or nil.
function Menu.poll(w, view)
    for i, nav in ipairs(view.nav) do if w.nav[i]:clicked() then return nav.action end end
    if w.sound:clicked() then return { "sound" } end
    if w.graphics:clicked() then return { "graphics" } end
    local card = view.card
    if not card then return nil end
    for i = 1, Menu.CELLS do
        local cell = card.cells[i]
        if cell and cell.action and w.cells[i]:clicked() then return cell.action end
    end
    if w.back:clicked() then return card.back.action end
    if card.alt and w.alt:clicked() then return card.alt.action end
    if card.confirm and card.confirm.action and w.confirm:clicked() then return card.confirm.action end
    return nil
end

return Menu
