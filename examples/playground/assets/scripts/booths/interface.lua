local Widgets = Modules.require("vetrace/ui/widgets.lua")
local ITEMS = { "First", "Second", "Third", "Fourth" }

return {
    ready = function(booth)
        booth.widgets = {
            card = Widgets.find("Ui card", { alpha = 0.92 }), title = Widgets.find("Ui title"):set_text("Interface"),
            button = Widgets.find("Ui button"), off = Widgets.find("Ui off"):set_text("Switched off"):set_enabled(false),
            wrap = Widgets.find("Ui wrap"):set_text("Long text goes on in the next line when it reaches the end of its box. Click the text field to write in it."),
        }
        booth.clicks, booth.text, booth.typing = 0, "", false
    end,

    leave = function(booth) booth.typing = false end,

    update = function(booth)
        local w, here = booth.widgets, booth.here and not booth.game.menu and not booth.game.hidden
        for _, widget in pairs(w) do widget:show(here) end
        w.button:set_text(booth.clicks == 0 and "Click me" or booth.clicks .. " clicks")

        local list, field = Scene.find_by_name("Ui list"), Scene.find_by_name("Ui field")
        local swatch = Scene.find_by_name("Ui swatch"):get_component("vetrace.ui.color_rect")
        if booth.shown ~= here then
            booth.shown = here
            -- These two always draw a frame.
            if here then
                list:add_component("vetrace.ui.list", { items = ITEMS, selected = 1 })
                field:add_component("vetrace.ui.text_editor", { placeholder = "Write here", text = booth.text })
            else
                list:remove_component("vetrace.ui.list")
                field:remove_component("vetrace.ui.text_editor")
            end
            swatch.alpha = here and 1 or 0
            -- The mouse is for the camera everywhere else.
            booth.game.free_mouse = here
            Application.set_cursor_mode(not here and not booth.game.menu, here or booth.game.menu)
        end
        if not here then return end
        swatch.color.x = 0.5 + 0.5 * math.sin(booth.time)
        swatch.color.y = 0.5 + 0.5 * math.sin(booth.time + 2)

        if w.button:clicked() then booth.clicks = booth.clicks + 1; Audio.play("assets/audio/click.wav", 0.6) end
        if Input.mouse_button_pressed("Left") then booth.typing = UI.contains(field) end
        if booth.typing then
            booth.text = (booth.text .. (Input.text_input() or "")):sub(1, 18)
            if Input.key_pressed("Backspace") then booth.text = booth.text:sub(1, -2) end
            if Input.key_pressed("Enter") or Input.key_pressed("Escape") then booth.typing = false end
        end
        local editor = field:get_component("vetrace.ui.text_editor")
        if not editor then return end
        if editor.text ~= booth.text then editor.text = booth.text end
        if editor.focused ~= booth.typing then editor.focused = booth.typing end
    end,

    checks = {
        ["widgets can be changed"] = function(booth)
            local label = Scene.find_by_name("Hud title"):get_component("vetrace.ui.label")
            return booth.widgets.button.kind == "button" and #label.text > 0
        end,
    },
}
