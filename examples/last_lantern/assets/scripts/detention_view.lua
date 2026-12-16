-- The cell is presentation-only, outside both Field maps. Never write this
-- position to the match or to network snapshots: host keeps the field pose.
local Cell = { X = 80, HALF_X = 2.4, HALF_Z = 2.8, SPEED = 2.1 }

function Cell.enter()
    return {x=Cell.X,z=1.85,yaw=0,pitch=-.04}
end

local function clamp(value, low, high)
    return math.max(low,math.min(value,high))
end

function Cell.move(cell,yaw,pitch,forward,strafe,dt)
    local norm=math.max(1,math.sqrt(forward^2+strafe^2))
    local s,c=math.sin(yaw),math.cos(yaw)
    local scale=clamp(dt,0,.1)*Cell.SPEED/norm
    cell.x=clamp(cell.x+(s*forward+c*strafe)*scale,Cell.X-Cell.HALF_X,Cell.X+Cell.HALF_X)
    cell.z=clamp(cell.z+(-c*forward+s*strafe)*scale,-Cell.HALF_Z,Cell.HALF_Z)
    cell.yaw,cell.pitch=yaw,pitch
end

function Cell.camera(cell)
    local y, c=1.56,math.cos(cell.pitch)
    Camera.set_position(cell.x,y,cell.z)
    Camera.set_target(cell.x+math.sin(cell.yaw)*c,y+math.sin(cell.pitch),cell.z-math.cos(cell.yaw)*c)
end

return Cell
