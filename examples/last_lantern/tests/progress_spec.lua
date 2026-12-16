dofile("tests/modules.lua")
local function load(name) return dofile("assets/scripts/"..name..".lua") end
local P,Perks,Round=load("progress"),load("perks"),load("round")

-- A new profile owns exactly the free starter perks and equips them.
local fresh=P.new(Perks)
assert(fresh.credits==0 and fresh.streak==0)
local starters=0
for _,perk in ipairs(Perks.catalog) do
    if P.price(perk.id) then assert(not fresh.owned[perk.id],perk.id)
    else assert(fresh.owned[perk.id],perk.id); starters=starters+1 end
end
assert(starters==3,"one free perk per faction")
for faction,id in pairs(fresh.loadout) do assert(fresh.owned[id],faction) end

-- Days are whole UTC days.
assert(P.day_of(0)==0 and P.day_of(86399.9)==0 and P.day_of(86400)==1)
assert(P.day_of(nil)==nil and P.day_of(-1)==nil and P.day_of(0/0)==nil)

-- The shop shows the same 3 distinct buyable perks all day, and changes between days.
local today=20000
local a,b=P.shop(Perks,today),P.shop(Perks,today)
assert(#a==3)
for i=1,3 do
    assert(a[i]==b[i] and P.price(a[i]),"stable and buyable")
    for j=i+1,3 do assert(a[i]~=a[j],"distinct") end
end
local changed=false
for d=today+1,today+10 do
    local o=P.shop(Perks,d)
    if o[1]~=a[1] or o[2]~=a[2] or o[3]~=a[3] then changed=true end
end
assert(changed,"rotation")
local seen={}
for d=1,200 do for _,id in ipairs(P.shop(Perks,d)) do seen[id]=true end end
for id in pairs(P.PRICES) do assert(seen[id],"every buyable perk shows up: "..id) end

-- Buying: today's offers only, needs credits, once.
local profile=P.new(Perks)
local offer=a[1]
local ok,why=P.buy(Perks,profile,today,offer)
assert(not ok and why:find("more credits"))
profile.credits=P.price(offer)+5
assert(P.buy(Perks,profile,today,offer) and profile.owned[offer] and profile.credits==5)
assert(select(2,P.buy(Perks,profile,today,offer))=="Already owned.")
local absent
for id in pairs(P.PRICES) do
    local listed=false
    for _,o in ipairs(a) do if o==id then listed=true end end
    if not listed then absent=id end
end
profile.credits=9999
assert(not P.buy(Perks,profile,today,absent),"not in today's shop")
assert(not P.buy(Perks,profile,today,"steady_pulse"),"starters aren't sold")

-- Daily reward: once a day, the streak grows on consecutive days and resets after a gap.
local d=P.new(Perks)
assert(P.claim(d,nil)==nil,"no clock, no reward")
assert(P.claim(d,100)==P.DAILY_BASE and d.streak==1)
assert(P.claim(d,100)==nil and not P.can_claim(d,100))
assert(P.claim(d,101)==P.DAILY_BASE+P.DAILY_STEP and d.streak==2)
assert(P.claim(d,105)==P.DAILY_BASE and d.streak==1,"gap resets")
for day=106,120 do P.claim(d,day) end
assert(d.streak==P.DAILY_STREAK_CAP)
assert(P.daily_amount(d,121)==P.DAILY_BASE+(P.DAILY_STREAK_CAP-1)*P.DAILY_STEP,"capped")
assert(not P.claim(d,99),"no reclaiming the past (clock moved back)")

-- Match rewards, from the end-of-match view.
assert(P.match_reward("Town","Town","Doctor",true)==P.MATCH_CREDITS+P.WIN_CREDITS+P.SURVIVE_CREDITS)
assert(P.match_reward("Town","Mafia","Mafia",false)==P.MATCH_CREDITS)
assert(P.match_reward("Jester","Neutral","Jester",false)==P.MATCH_CREDITS+P.WIN_CREDITS,"Jester solo win")
assert(P.match_reward("Town","Town",nil,true)==0,"spectators who never had a role earn nothing")
assert(Round.faction("Doctor")=="Town" and Round.faction("Jester")=="Neutral")

-- The loadout only steps through owned perks.
local c=P.new(Perks)
assert(P.cycle(Perks,c,"Mafia",1)=="long_reach" or c.loadout.Mafia=="long_reach","only the starter is owned")
c.owned.hair_trigger=true
P.cycle(Perks,c,"Mafia",1)
assert(c.loadout.Mafia=="hair_trigger","skips locked Overcharge and Cold Blood")
P.cycle(Perks,c,"Mafia",1)
assert(c.loadout.Mafia=="long_reach","wraps past locked Clean Gloves")

-- Saves round-trip, and junk can't grant anything.
local store={}
local storage={
    read_json=function(path) return store[path] end,
    write_json=function(path,value) store[path]=value end,
}
c.credits=321
assert(P.save(c,storage))
local back=P.load(Perks,storage)
assert(back.credits==321 and back.owned.hair_trigger and back.loadout.Mafia=="long_reach")
store[P.PATH]={credits=-5,owned={bogus=true,cold_blood="yes",overcharge=true},
    loadout={Mafia="deep_rot",Town="calm_mind"},streak=99,claimed_day="x"}
local junk=P.load(Perks,storage)
assert(junk.credits==0 and not junk.owned.bogus and not junk.owned.cold_blood and junk.owned.overcharge)
assert(junk.loadout.Mafia=="long_reach","wrong faction is dropped")
assert(junk.loadout.Town=="steady_pulse","unowned perks are dropped")
assert(junk.streak==P.DAILY_STREAK_CAP and junk.claimed_day==nil)
store[P.PATH]={credits=1e12}
assert(P.load(Perks,storage).credits==P.MAX_CREDITS)
local broken={read_json=function() error("bad json") end,write_json=function() error("read-only") end}
assert(P.load(Perks,broken).credits==0,"a broken save starts fresh")
assert(not P.save(c,broken))
assert(P.load(Perks,nil).credits==0 and not P.save(c,nil))

print("progress_spec ok")

-- The client pays itself once per finished match and saves straight away.
do
    local LanUI=load("lan_ui")
    local saved={}
    Storage={read_json=function(p) return saved[p] end,write_json=function(p,v) saved[p]=v end}
    local self={progress=P,profile=P.new(Perks),rules=Round}
    self.loadout=self.profile.loadout
    local lan={}
    local view={phase="ended",winner="Mafia",role="Mafia",players={{alive=true},{alive=false}}}
    LanUI.award(self,lan,view,1)
    assert(lan.award==P.MATCH_CREDITS+P.WIN_CREDITS+P.SURVIVE_CREDITS and self.profile.credits==lan.award)
    assert(saved[P.PATH].credits==lan.award,"saved")
    local guest={}
    LanUI.award(self,guest,{phase="ended",winner="Town",players={{alive=true}}},1)
    assert(guest.award==nil,"no role, no pay")
    Storage=nil
end
