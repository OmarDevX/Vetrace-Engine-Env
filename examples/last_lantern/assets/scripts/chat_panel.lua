-- HUD-only communications view. The host serves only authorized history pages.
local Panel = {}
local channels = {"here","mafia","veil","realm"}
local titles = {here="Here",mafia="Mafia",veil="Veil",realm="Realm"}
local actions = {here="chat",mafia="mafia_chat",veil="faction_chat",realm="realm_chat"}
local PAGE, LIMIT = 6, 80

local function write(label, value)
    if label.text~=value then label.text=value end
end

local function button(w, visible, caption, active, enabled)
    local state=w.state
    if state.visible~=visible then
        state.visible=visible
        w.material.alpha=visible and 1 or 0
        w.style.border_alpha=visible and .72 or 0
    end
    caption=visible and caption or ""
    if w.button.text~=caption then w.button.text=caption end
    local allowed=visible and enabled
    if w.button.enabled~=allowed then w.button.enabled=allowed end
    if state.active~=active then
        state.active=active
        local c=w.material.base_color
        if active then c.x,c.y,c.z=.12,.34,.38
        else c.x,c.y,c.z=.10,.17,.21 end
    end
end

function Panel.mount(hud)
    local widgets={buttons={},labels={}}
    for _,id in ipairs({"Toggle","here","mafia","veil","realm","Older","Newer","Latest","Send"}) do
        local a=hud.actor("Chat "..id)
        widgets.buttons[id]={actor=a,state={},button=hud.component(a,"vetrace.ui.button"),
            style=hud.component(a,"vetrace.ui.visual_style"),material=hud.component(a,"vetrace.render.material")}
    end
    for _,id in ipairs({"Info","Compose 1","Compose 2","Help"}) do
        widgets.labels[id]=hud.component(hud.actor("Chat "..id),"vetrace.ui.label")
    end
    for i=1,PAGE*2 do widgets.labels[i]=hud.component(hud.actor("Chat Row "..i),"vetrace.ui.label") end
    widgets.shell=hud.component(hud.actor("Chat Panel"),"vetrace.ui.panel")
    widgets.composer=hud.component(hud.actor("Chat Compose background"),"vetrace.ui.panel")
    return widgets
end

function Panel.hide(w, toggle)
    if w.shell.alpha~=0 then w.shell.alpha=0 end
    if w.composer.alpha~=0 then w.composer.alpha=0 end
    for id,b in pairs(w.buttons) do button(b,toggle==true and id=="Toggle","C   Chat",false,true) end
    for _,label in pairs(w.labels) do write(label,"") end
end

function Panel.next_channel(allowed,current)
    local start=0
    for i,key in ipairs(channels) do if key==current then start=i end end
    for i=1,#channels do
        local key=channels[1+(start+i-1)%#channels]
        if allowed[key] then return key end
    end
end

-- 6 complete messages, including lines up to the 80-character input limit.
function Panel.split(text, columns)
    local n=columns or 61
    if #text<=n then return text,"" end
    local first=text:sub(1,n)
    local space=first:match("^.*()%s")
    local at=space and space>n-18 and space or n+1
    return text:sub(1,at-1),text:sub(at):match("^%s*(.*)$")
end

local function pressed(w,id)
    local b=w.buttons[id]
    return b.button.enabled and UI.button(b.actor).clicked
end

local function cursor(lan,open)
    local captured=lan.field and not lan.paused and not open
    Window.set_cursor(not captured,captured)
end

local function select(s,key)
    s.channel,s.offset,s.page,s.poll,s.total,s.epoch=key,0,nil,0,0,nil
end

local function display(w,s,allowed,now)
    if w.shell.alpha~=.96 then w.shell.alpha=.96 end
    if w.composer.alpha~=.95 then w.composer.alpha=.95 end
    button(w.buttons.Toggle,true,"Esc  Hide chat",true,true)
    for _,key in ipairs(channels) do
        button(w.buttons[key],allowed[key]~=nil,titles[key],s.channel==key,true)
    end
    local page,label=s.page,"Loading messages…"
    if page then
        label=page.total==0 and "No messages yet."
            or string.format("%d–%d of %d   %s",math.max(1,page.total-page.offset-#page.rows+1),
                page.total-page.offset,page.total,page.offset==0 and "•  Latest" or "•  Scrollback")
    end
    write(w.labels.Info,label)
    button(w.buttons.Older,true,"Older",false,page and page.offset+#page.rows<page.total or false)
    button(w.buttons.Newer,true,"Newer",false,s.offset>0)
    button(w.buttons.Latest,true,"Latest",false,s.offset>0)
    local rows=page and page.rows or {}
    for i=1,PAGE do
        local row=rows[i]
        local a,b="",""
        if row then a,b=Panel.split((row.name or "Guest")..": "..row.text) end
        write(w.labels[i*2-1],a)
        write(w.labels[i*2],b)
    end
    local can_write=allowed[s.channel] and allowed[s.channel].write
    local a,b
    if can_write then
        a,b=Panel.split(s.draft~="" and ("> "..s.draft) or "Type a message…",49)
        if (s.retry_at or 0)>now then b="Wait a moment before sending another message." end
    else a,b="Read only in this phase.","" end
    write(w.labels["Compose 1"],a)
    write(w.labels["Compose 2"],b)
    button(w.buttons.Send,true,"Send",false,can_write==true)
    write(w.labels.Help,"Tab switches channels  /  Wheel or arrows scroll  /  Enter sends  /  Esc closes")
end

function Panel.update(w,lan,view,seat,send,view_changed)
    local allowed=view and view.chat_channels or {}
    local first=Panel.next_channel(allowed,nil)
    local s=lan.chat_ui
    if not first then
        if s and s.open then cursor(lan,false) end
        lan.chat_ui=nil
        Panel.hide(w,false)
        return false
    end
    if not s then s={channel=first,offset=0,poll=0,draft=""}; lan.chat_ui=s end
    if not allowed[s.channel] then
        s.draft=""
        select(s,first)
    end
    local shortcut
    if not s.open then
        Panel.hide(w,true)
        if Input.key_pressed("F8") then shortcut=allowed.mafia and "mafia" or allowed.veil and "veil" end
        if Input.key_pressed("Y") and allowed.realm then shortcut="realm" end
        if Input.key_pressed("T") and not lan.field and allowed.here then shortcut="here" end
        if Input.key_pressed("C") or shortcut or pressed(w,"Toggle") then
            s.open=true
            select(s,shortcut or s.channel)
            cursor(lan,true)
        else return false end
    elseif view_changed then
        cursor(lan,true)
        s.poll=0
    end
    if s.epoch~=allowed[s.channel].epoch then
        s.offset,s.page,s.poll,s.total,s.epoch=0,nil,0,0,allowed[s.channel].epoch
    end
    if not shortcut and s.open and s.drawn and (Input.key_pressed("Escape") or pressed(w,"Toggle")) then
        s.open,s.drawn,s.draft=false,false,""
        cursor(lan,false)
        Panel.hide(w,true)
        return true
    end
    if s.drawn then
        local channel=Input.key_pressed("Tab") and Panel.next_channel(allowed,s.channel)
        for _,key in ipairs(channels) do if allowed[key] and pressed(w,key) then channel=key end end
        if channel and channel~=s.channel then
            -- Don't accidentally send a draft to another audience.
            s.draft=""
            select(s,channel)
        end
        if s.epoch~=allowed[s.channel].epoch then s.epoch=allowed[s.channel].epoch end
        local _,wheel=Input.mouse_wheel_delta()
        local delta=pressed(w,"Older") and PAGE or (pressed(w,"Newer") and -PAGE or 0)
        if delta==0 then
            if Input.key_pressed("ArrowUp") then delta=1
            elseif Input.key_pressed("ArrowDown") then delta=-1
            elseif wheel~=0 and lan.time>=(s.wheel_at or 0) then
                delta=wheel>0 and 2 or -2
                s.wheel_at=lan.time+.15
            end
        end
        local oldest=math.max(0,(s.total or 0)-PAGE)
        local offset=pressed(w,"Latest") and 0 or math.min(oldest,math.max(0,s.offset+delta))
        if offset~=s.offset then s.offset,s.poll,s.page=offset,0,nil end
        if allowed[s.channel].write then
            s.draft=(s.draft..Input.text_input():gsub("[^ -~]","")):sub(1,LIMIT)
            if Input.key_pressed("Backspace") then s.draft=s.draft:sub(1,-2) end
            if (Input.key_pressed("Enter") or pressed(w,"Send")) and s.draft:find("%S") then
                if lan.time>=(s.next_send or 0) and send(lan,seat,actions[s.channel],nil,{text=s.draft}) then
                    s.draft,s.next_send,s.offset,s.poll="",lan.time+2.15,0,0
                else s.retry_at=lan.time+2 end
            end
        end
    end
    if lan.mode=="host" then
        if lan.time>=s.poll and (s.offset==0 or not s.page) then
            s.page=lan.match.chat_page(lan.game,seat,s.channel,s.offset)
            s.poll=lan.time+.19
        end
    else
        local p=lan.link.chat_page()
        if p and p.channel==s.channel and p.epoch==s.epoch and p.requested==s.offset
            and (s.offset==0 or not s.page) then s.page=p end
        if lan.time>=s.poll and (s.offset==0 or not s.page) then
            lan.link.request_chat(s.channel,s.offset)
            s.poll=lan.time+.33
        end
    end
    if s.page then s.total=s.page.total end
    display(w,s,allowed,lan.time)
    s.drawn=true
    return true
end

return Panel
