-- Adapter between lan_session and the native Vetrace UDP API.
local Transport = {}
local CHANNEL = "last-lantern"
local DEFAULT_ADDRESS = "127.0.0.1:28842"
local POLL_LIMIT = 64

local function normalize(raw, allow_zero)
    if type(raw) ~= "string" then return nil, "Enter an IPv4 address and port." end
    local a, b, c, d, p = string.match(raw, "^%s*(%d%d?%d?)%.(%d%d?%d?)%.(%d%d?%d?)%.(%d%d?%d?):(%d%d?%d?%d?%d?)%s*$")
    if not a then return nil, "Enter an IPv4 address and port." end
    a, b, c, d, p = tonumber(a), tonumber(b), tonumber(c), tonumber(d), tonumber(p)
    if a > 255 or b > 255 or c > 255 or d > 255 or p > 65535 or (p == 0 and not allow_zero) then
        return nil, "IPv4 address or port is out of range."
    end
    local loopback = a == 127
    local private = loopback or a == 10 or (a == 172 and b >= 16 and b <= 31) or (a == 192 and b == 168)
    if not private then return nil, "Use a loopback or private LAN address." end
    return string.format("%d.%d.%d.%d:%d", a, b, c, d, p), nil, loopback
end

function Transport.open(opts)
    if opts.mode ~= "host" and opts.mode ~= "join" then return nil, "Select host or join." end
    if not opts.protocol or type(opts.now) ~= "function" then return nil, "LAN session is not configured." end
    local address, err, loopback = normalize(opts.address or DEFAULT_ADDRESS, opts.mode == "host")
    if not address then return nil, err end
    local net = opts.net or Net
    if type(net) ~= "table" then return nil, "Vetrace UDP is unavailable." end
    local bind = address
    if opts.mode == "join" then
        -- An ephemeral reply socket, not a server. A joiner on a LAN needs the OS
        -- to pick its interface; received packets still must match the exact host.
        bind = loopback and "127.0.0.1:0" or "0.0.0.0:0"
    end
    local opened = false
    local ok, result = pcall(function()
        if net.is_open(CHANNEL) then error("A LAN link is already open.") end
        net.open(CHANNEL, bind)
        opened = true
        return net.local_addr(CHANNEL)
    end)
    if not ok then
        if opened then pcall(net.close, CHANNEL) end
        return nil, tostring(result)
    end

    local closed, last_error = false, nil
    local function send(addr, data)
        local sent, problem = pcall(net.send, CHANNEL, addr, data)
        if not sent then last_error = tostring(problem) end
    end
    local protocol = opts.protocol
    local cfg = {
        now = opts.now, send = send, host = address, on_intent = opts.on_intent, on_chat_page=opts.on_chat_page,
        on_join = opts.on_join, on_leave = opts.on_leave, can_join = opts.can_join,
        max_seats = opts.max_seats, map_id = opts.map_id,
    }
    local is_host = opts.mode == "host"
    local session = is_host and protocol.host(cfg) or protocol.join(cfg)
    local link = { address = is_host and result or address, local_address = result }

    function link.update()
        if closed then return false, "LAN link is closed." end
        last_error = nil
        local read, inbox = pcall(net.poll, CHANNEL, (opts.max_seats or 6)>6 and POLL_LIMIT*2 or POLL_LIMIT)
        if read then
            for _, item in ipairs(inbox) do
                if type(item.addr) == "string" and type(item.data) == "table" then
                    session.receive(item.addr, item.data)
                end
            end
        else
            last_error = tostring(inbox)
        end
        session.poll()
        return last_error == nil, last_error
    end

    function link.publish(state)
        if closed or not is_host then return false end
        last_error = nil
        session.publish(state)
        return last_error == nil, last_error
    end

    function link.intent(msg)
        if closed or is_host then return false end
        last_error = nil
        local accepted = session.intent(msg)
        return accepted and last_error == nil, last_error
    end

    function link.view()
        if closed then return nil, nil end
        if is_host then return nil, 1 end
        return session.view, session.seat
    end

    function link.request_chat(channel,offset)
        if closed or is_host then return false end
        last_error=nil
        local accepted=session.request_chat(channel,offset)
        return accepted and last_error==nil,last_error
    end

    function link.chat_page()
        if closed or is_host then return nil end
        return session.chat_page()
    end

    function link.map_problem()
        return not closed and session.problem or nil
    end

    function link.close()
        if closed then return true end
        local ok_close, problem = pcall(net.close, CHANNEL)
        if ok_close then closed = true end
        return ok_close, not ok_close and tostring(problem) or nil
    end

    return link
end

return Transport
