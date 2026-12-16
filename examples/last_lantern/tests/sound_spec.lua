local Sound = dofile("assets/scripts/sound.lua")
assert(not Sound.play("dusk"))
local calls = 0
Audio = { play = function(path, level)
    assert(path == "assets/audio/dusk.wav" and level > 0 and level < 1)
    calls = calls + 1
end }
assert(Sound.play("dusk") and calls == 1)
assert(not Sound.play("bad_key") and calls == 1)
assert(Sound.toggle() and not Sound.play("dusk"))
assert(not Sound.set_muted(false) and Sound.play("dusk") and calls == 2)
Audio.play = function() error("backend absent") end
assert(not Sound.play("dusk"))
print("sound checks passed")
