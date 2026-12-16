dofile("tests/modules.lua")
local function m(n)return dofile("assets/scripts/"..n..".lua") end
local Match,Lan,Roles,Veil=m("lan_match"),m("lan_session"),m("realm_roles"),m("veil_awakening")
local p={}
for id,role in ipairs({"Mafia","Town","Harbinger","Town"}) do
    p[id]={alive=true,name="P"..id,role=role}
end
local box={{sender=4,text="Realm only"}}
local realm=Roles.new()
realm.pairs[2],realm.pairs[4],realm.chat[2],realm.chat[4]=4,2,box,box
realm.realms[4]=true
local veil=Veil.new(p)
veil.awake=true
local g={round={phase="night",players=p},realm=realm,realm_api=Roles,chat={},mafia_chat={{name="P1",text="Mafia only"}},
    special={veil=veil},rules=m("round")}
for i=1,48 do g.chat[i]={name="P1",text="Here "..i} end
assert(Match.chat_page(g,2,"here",0).rows[1].text=="Here 43")
assert(Match.chat_page(g,2,"here",6).rows[6].text=="Here 42")
assert(Match.chat_page(g,2,"here",48).offset==47)
assert(not Match.chat_page(g,2,"mafia",0) and Match.chat_page(g,1,"mafia",0).rows[1].text=="Mafia only")
assert(not Match.chat_page(g,1,"realm",0))
assert(Match.chat_page(g,2,"realm",0).rows[1].name=="Other guest")
assert(Match.chat_page(g,4,"realm",0).rows[1].name=="You")
g.round.phase="dawn"
assert(not Match.chat_page(g,4,"realm",0))
assert(Match.chat_page(g,2,"here",0).total==48)

local host,client,reply
local now=3
local state={players=p,phase="night",chat_channels={[2]={here={write=false,epoch="0"}}}}
host=Lan.host({now=function()return now end,send=function(_,packet) reply=packet end,
    on_chat_page=function(seat,key,offset)return Match.chat_page(g,seat,key,offset) end})
client=Lan.join({host="host",attempt=9,now=function()return now end,
    send=function(_,packet) host.receive("guest",packet) end})
client.poll()
assert(client.receive("host",reply))
host.publish(state)
assert(client.receive("host",reply))
assert(client.request_chat("here",12) and client.receive("host",reply))
assert(client.chat_page().requested==12 and client.chat_page().rows[6].text=="Here 36")
local stale=reply
now=4
assert(client.request_chat("mafia",0))
assert(not client.receive("host",stale)) -- Old request can't replace the pending page.
assert(client.receive("host",reply) and not client.chat_page())
assert(not client.request_chat("here",99))
now=5
assert(client.request_chat("here",0))
local late=reply
state.chat_channels[2].here.epoch="1"
host.publish(state)
assert(client.receive("host",reply))
assert(not client.receive("host",late) and not client.chat_page()) -- Rematch without an observed lobby gap.
g.round.phase="night"
state.chat_channels[2].realm={write=true,epoch="0:1"}
g.round.day=1
host.publish(state)
assert(client.receive("host",reply))
now=6
assert(client.request_chat("realm",0))
late=reply
g.round.day=2
state.chat_channels[2].realm={write=true,epoch="0:2"}
host.publish(state)
assert(client.receive("host",reply))
assert(not client.receive("host",late) and not client.chat_page()) -- New pairing can skip an observed expiry.

print("Chat history: pagination, phase persistence, private actors, anonymously labeled realm, and wire replay passed")
