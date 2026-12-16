local function load(n) return dofile("assets/scripts/"..n..".lua") end
local Menu,Round,Perks,Progress,Modifiers=load("main_menu"),load("round"),load("perks"),load("progress"),load("modifiers")
local profile=Progress.new(Perks)
local ctx={rules=Round,perks=Perks,progress=Progress,profile=profile,loadout=profile.loadout,modifiers=Modifiers,
    modifier_set={},room_size=6,today=20000,map_label="Watch Room",version="0.15.0"}
local m=Menu.new()

-- Home: seven entries, no card, Play focused; keys move and open.
local view=Menu.view(m,ctx)
assert(#view.nav==Menu.NAV and not view.card and view.nav[1].focused and view.nav[1].text=="Play")
assert(view.status=="6 SEATS   /   TRIALS   /   NO MODIFIERS" and view.profile:find("CREDITS"))
assert(view.version=="MAP  WATCH ROOM   /   V0.15.0" and view.sound=="Sound: on")
Menu.key(m,"ArrowUp")
assert(m.focus==Menu.NAV and Menu.view(m,ctx).nav[Menu.NAV].focused)
Menu.key(m,"ArrowDown"); Menu.key(m,"S")
assert(m.focus==2)
assert(Menu.key(m,"Enter")==nil and m.screen=="practice")
assert(Menu.act(m,{"open","play"})[1]=="play" and m.screen=="practice","Play starts at once and leaves the screen")

-- Practice: every role, faction tones, pick then confirm.
view=Menu.view(m,ctx)
local roles=Menu.roles(Round)
assert(#roles==17 and #roles<=Menu.CELLS and #view.card.cells==#roles)
local tones={}
for _,cell in ipairs(view.card.cells) do tones[cell.tone]=true; assert(cell.detail[2] and cell.detail[2]~="",cell.text) end
assert(tones.Town and tones.Mafia and tones.Veil and tones.Neutral)
assert(view.card.cells[4].text=="Civilian" and not view.card.confirm.enabled)
assert(Menu.act(m,view.card.cells[2].action)==nil and m.picked=="Doctor")
view=Menu.view(m,ctx)
assert(view.card.cells[2].selected and view.card.confirm.text=="Play as Doctor" and view.card.detail[1]:find("Town faction"))
local effect=Menu.act(m,view.card.confirm.action)
assert(effect[1]=="practice" and effect[2]=="Doctor")
assert(Menu.act(m,view.card.alt.action)[1]=="play")
assert(Menu.key(m,"Escape")==nil and m.screen=="home" and m.picked==nil)

-- Loadout: one row per faction; locked perks can't be equipped.
Menu.act(m,{"open","loadout"})
view=Menu.view(m,ctx)
local town,mafia,veil=view.card.cells[1],view.card.cells[6],view.card.cells[11]
assert(town.tone=="Town" and mafia.tone=="Mafia" and veil.tone=="Veil")
assert(town.selected and town.enabled and town.action[1]=="equip" and town.action[2]=="Town")
local locked
for _,cell in pairs(view.card.cells) do if not cell.enabled then locked=cell end end
assert(locked and locked.text:find("%d+c$"),"locked perks show their price")
assert(view.card.detail[2]:find("Town: ") and view.card.detail[2]:find("Veil: "))

-- Shop: three offers and the daily reward; buying needs credits.
Menu.act(m,{"open","shop"})
view=Menu.view(m,ctx)
local offers=Progress.shop(Perks,ctx.today)
assert(#view.card.cells==#offers+1 and view.card.cells[#offers+1].action[1]=="claim")
assert(view.card.cells[#offers+1].enabled,"a new profile can claim today's reward")
Menu.act(m,view.card.cells[1].action)
view=Menu.view(m,ctx)
assert(view.card.cells[1].selected and view.card.confirm.action[1]=="buy" and view.card.confirm.enabled==(profile.credits>=Progress.price(offers[1])))
profile.credits=5000
assert(Menu.view(m,ctx).card.confirm.enabled)

-- Rules: room size and vote style, then modifier toggles; effects go to the game.
Menu.act(m,{"open","rules"})
view=Menu.view(m,ctx)
assert(not view.card.cells[1].enabled and view.card.cells[2].text=="6 seats" and view.card.cells[3].enabled)
assert(view.card.cells[4].text=="Trials" and view.card.cells[4].selected)
assert(Menu.act(m,view.card.cells[3].action)[1]=="seats")
ctx.room_size,ctx.trial_mode=Round.MAX_SEATS,false
ctx.modifier_set=Modifiers.toggle({}, "no_skips")
view=Menu.view(m,ctx)
assert(view.card.cells[1].enabled and not view.card.cells[3].enabled and view.card.cells[4].text=="Standard")
assert(view.card.cells[8].text=="No Skips" and view.card.cells[8].selected and view.card.cells[8].action[2]=="no_skips")
assert(view.status:find("STANDARD") and view.status:find("1 MODIFIER"))

-- LAN: typing only takes address characters; connect returns the address.
assert(not Menu.type(m,"1"),"typing only works on the LAN screens")
Menu.act(m,{"open","host"})
view=Menu.view(m,ctx)
assert(view.card.field_empty and view.card.cells[4] and view.card.confirm.text=="Open lobby")
assert(Menu.type(m,"19a2.168.1.5:28842x"))
Menu.type(m,"",true)
assert(m.address=="192.168.1.5:2884")
m.problem="Couldn't open LAN: busy"
assert(Menu.view(m,ctx).card.detail[1]=="Couldn't open LAN: busy")
Menu.type(m,"2")
assert(m.problem==nil)
effect=Menu.act(m,Menu.view(m,ctx).card.confirm.action)
assert(effect[1]=="lan" and effect[2]=="host" and effect[3]=="192.168.1.5:28842")
Menu.act(m,{"open","join"})
view=Menu.view(m,ctx)
assert(not view.card.cells[1] and Menu.act(m,view.card.confirm.action)[2]=="join")
assert(Menu.act(m,view.card.back.action)==nil and m.screen=="home")

assert(Menu.room_size(6,-1,20)==6 and Menu.room_size(19,1,20)==20 and Menu.room_size(nil,1,20)==7)

-- Wrapping keeps long briefs to the lines the card has.
local lines=Menu.wrap(string.rep("word ",80),40,2)
assert(#lines==2 and #lines[1]<=40)
assert(#Menu.wrap("",40,2)==0)
print("Main menu: navigation, practice, loadout, shop, rules and LAN screens passed")
