-- Original local feedback cues. No client or network state is sent.
local Sound = {}
local muted = false
local levels = { dusk=.55, emp_on=.61, emp_off=.48, strike=.61, shield=.55, dawn=.58, vote=.45, step=.31, mirage_breath=.47, gunshot=.66 }
function Sound.play(name)
    local level = levels[name]
    if muted or not level or not Audio or not Audio.play then return false end
    local ok = pcall(Audio.play, "assets/audio/" .. name .. ".wav", level)
    return ok
end
function Sound.set_muted(value)
    muted = value == true
    return muted
end
function Sound.toggle() return Sound.set_muted(not muted) end
return Sound
