dofile("tests/modules.lua")
local Panel=dofile("assets/scripts/chat_panel.lua")
local setup=dofile("assets/scripts/lan_ui.lua")
local keys,text,wheel,click={},"",0,nil
local cursor
Input={key_pressed=function(k) return keys[k] end,text_input=function() return text end,
    mouse_wheel_delta=function() return 0,wheel end}
Window={set_cursor=function(_,grab) cursor=grab end}
UI={button=function(id) return {clicked=id==click} end}
local components={}
local hud={actor=function(s) return s end,component=function(actor,id)
    local key=actor.."/"..id
    if not components[key] then components[key]={base_color={},text="",alpha=0} end
    return components[key]
end}
local w=Panel.mount(hud)
local sent={}
local lan={field=true,time=1, mode="host",game={}}
local allowed={here={write=false,epoch="a"},mafia={write=true,epoch="a"},realm={write=true,epoch="a:1"}}
local view={chat_channels=allowed}
lan.match={chat_page=function(_,_,channel,offset)
    local rows={}
    for n=1,6 do rows[n]={name="Someone",text=channel.."/"..offset.."/"..n} end
    return {rows=rows,total=21,offset=offset,epoch=allowed[channel].epoch}
end}
local function step(k,body,delta,c)
    keys=k and {[k]=true} or {}; text,wheel,click=body or "",delta or 0,c
    lan.time=lan.time+.25
    return Panel.update(w,lan,view,2,function(_,id,kind,_,data)
        assert(id==2)
        sent[#sent+1]={kind,data.text}; return true
    end)
end
assert(not step() and w.buttons.Toggle.button.enabled and w.shell.alpha==0)
assert(step("C") and cursor==false and w.labels[1].text=="Someone: here/0/1")
assert(step("Enter","secret") and #sent==0 and w.labels["Compose 1"].text:find("Read only",1,true))
assert(step(nil,nil,1) and w.labels[1].text=="Someone: here/2/1")
assert(step(nil,nil,1) and w.labels[1].text=="Someone: here/4/1")
assert(step(nil,nil,nil,"Chat Latest") and w.labels[1].text=="Someone: here/0/1")
assert(step("Tab") and w.labels[1].text=="Someone: mafia/0/1")
assert(step(nil,"wrong audience") and w.labels["Compose 1"].text:find("wrong audience",1,true))
assert(step(nil,nil,nil,"Chat realm") and w.labels[1].text=="Someone: realm/0/1")
assert(step("Enter","this is for realm") and sent[1][1]=="realm_chat" and sent[1][2]=="this is for realm")
assert(step(nil,nil,1) and w.labels[1].text=="Someone: realm/2/1")
allowed.realm.epoch="a:2"
assert(step() and w.labels[1].text=="Someone: realm/0/1")
allowed.realm=nil
assert(step() and not w.buttons.realm.button.enabled and w.labels[1].text=="Someone: here/0/1")
assert(step("Escape") and cursor==true and w.shell.alpha==0)
assert(not step() and not w.buttons.here.button.enabled)

local cfg={rules={MAX_SEATS=20},seats={"minus","plus","rules"}}
keys={Minus=true}
setup.settings(cfg)
assert(cfg.room_size==6)
keys={Equal=true}
for i=1,10 do setup.settings(cfg) end
assert(cfg.room_size==16)
for i=1,10 do setup.settings(cfg) end
assert(cfg.room_size==20)
keys,click={},"minus"; setup.settings(cfg,true)
assert(cfg.room_size==19)
click="rules"; setup.settings(cfg,true)
assert(cfg.trial_mode==false)
print("Chat tabs, wheel scrollback, read-only state, safe drafts, epoch reset and per-seat setup passed")
