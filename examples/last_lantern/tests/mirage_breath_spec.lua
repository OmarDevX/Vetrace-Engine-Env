local Effects = dofile("assets/scripts/effects.lua")
local Sound = dofile("assets/scripts/sound.lua")
local previous_audio, breaths = Audio, 0
Audio = {play=function(path, gain)
    if path == "assets/audio/mirage_breath.wav" then
        assert(gain < .5)
        breaths = breaths+1
    end
end}
local state = Effects.new(Sound)
local function advance(frames, terror, blind, phase, downed)
    for _ = 1,frames do
        Effects.update(state,.1,{phase=phase or "night",terror=terror,blind=blind,downed=downed})
    end
end
advance(50,2); assert(breaths == 0)
advance(2,3); assert(breaths == 0)
advance(1,3); assert(breaths == 1)
advance(28,4); assert(breaths == 1)
advance(2,4); assert(breaths == 2)
advance(80,4,true); assert(breaths == 2)
advance(2,3); assert(breaths == 2)
advance(1,3); assert(breaths == 3)
advance(80,4,false,nil,true); assert(breaths == 3)
Sound.set_muted(true); advance(40,4); assert(breaths == 3)
Sound.set_muted(false); advance(80,nil); assert(breaths == 3)
advance(80,4,false,"dawn"); assert(breaths == 3)
advance(3,4); assert(breaths == 4)
Audio = nil; assert(not Sound.play("mirage_breath"))
Audio = previous_audio
print("Mirage breathing uses private stage, resets cleanly, and respects mute")
