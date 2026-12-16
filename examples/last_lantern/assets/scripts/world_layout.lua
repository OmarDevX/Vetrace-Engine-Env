-- Authored service partitions and locker banks. Yaw 0: door spans X,
-- locker front faces -Z. Positions align to existing walkable geometry.
local function door(id,x,z,yaw)
    return {id=id,kind="door",x=x,z=z,yaw=yaw or 0}
end
local function locker(id,x,z,yaw)
    return {id=id,kind="locker",x=x,z=z,yaw=yaw or 0}
end

return {
    watch_room={
        door(1,-7.03,-4.22), door(2,7.05,-4.22),
        locker(3,-7.45,4.8,math.pi/2), locker(4,7.4,-7,-math.pi/2),
    },
    signal_yard={
        door(1,-10.25,-5.15), door(2,10.45,-6.12),
        locker(3,-8.35,1.55), locker(4,5.42,6.32,-math.pi/2),
    },
    midnight_mall={
        door(1,-25.06,1.72), door(2,13.37,-.86),
        locker(3,-28.55,2.65), locker(4,20.53,4.85,math.pi/2),
    },
}
