local Mirage=dofile("assets/scripts/veil_mirage.lua")
local state=Mirage.new(true)
local players={{name="Alice",role="Mirage",alive=true},
    {name="Bo",role="Doctor",alive=true},{name="Caz",role="Mafia",alive=true},
    {name="Dee",role="Town",alive=true},{name="Evan",role="Poisoner",alive=true}}
assert(not Mirage.perception(state,players,2))
assert(Mirage.cast(state,1,2,players))
local medium=assert(Mirage.perception(state,players,2))
assert(medium.tier==2 and medium.aliases[2]=="Bo")
assert(medium.aliases[1]~=players[1].name and players[1].name=="Alice")
assert(not Mirage.perception(state,players,1) and not Mirage.perception(state,players,3))
for i=1,#players do assert(type(medium.aliases[i])=="string") end
Mirage.tick(state,4)
assert(Mirage.cast(state,1,2,players))
local high=assert(Mirage.perception(state,players,2))
assert(high.tier==4 and high.seed==medium.seed)
for id,name in ipairs(medium.aliases) do assert(high.aliases[id]==name) end
local text="Hey, look! 123"
assert(Mirage.scramble(text,0,9)==text)
local lightly=Mirage.scramble("The lantern watcher whispered in the corridor.",1,9)
local light_text="The lantern watcher whispered in the corridor."
local differences=0
for i=1,#light_text do
    if light_text:sub(i,i)~=lightly:sub(i,i) then differences=differences+1 end
end
assert(differences>0 and differences<12)
local light_state=Mirage.new(true)
assert(Mirage.cast(light_state,1,4,players))
local light=assert(Mirage.perception(light_state,players,4))
assert(light.tier==1 and light.aliases==nil and type(light.seed)=="number")
local garbled=Mirage.scramble(text,4,9)
assert(garbled==Mirage.scramble(text,4,9) and garbled~=text and #garbled==#text)
for i=1,#text do
    local c=text:sub(i,i)
    assert((c:match("[A-Za-z]") and garbled:sub(i,i)~=c) or (not c:match("[A-Za-z]") and garbled:sub(i,i)==c))
end
assert(Mirage.scramble("Ça va?",4,9):sub(1,2)=="Ç")
local unchanged=high.aliases[4]
players[1].alive=false
assert(Mirage.perception(state,players,2).aliases[1]=="Alice")
assert(type(unchanged)=="string")
assert(Mirage.cleanse(state,2) and not Mirage.perception(state,players,2))
print("Mirage perception: victim-only aliases, tier stability, deterministic garble, and recovery passed")
