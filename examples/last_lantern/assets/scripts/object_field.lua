-- Layer dynamic world solids over an unchanged map. The same move/aim and
-- line-of-sight math is used in the authority and the joining player camera.
local ObjectField = {}

function ObjectField.wrap(base,world,rows)
    local field={base=base}
    for key,value in pairs(base) do field[key]=value end

    function field.move(pos,forward,strafe,dt)
        local old={x=pos.x,z=pos.z}
        base.move(pos,forward,strafe,dt)
        world.block_move(old,pos,rows())
        -- Dynamic axis sliding can only narrow, never bypass the static map.
        if not base.walkable(pos.x,pos.z) then pos.x,pos.z=old.x,old.z end
    end

    function field.restrict_gates(old,pos,spots)
        base.restrict_gates(old,pos,spots)
        world.block_move(old,pos,rows())
    end

    function field.walkable(x,z)
        return base.walkable(x,z) and world.clear_line(rows(),{x=x,z=z},{x=x,z=z})
    end

    function field.reachable(points,i,j,range)
        return base.reachable(points,i,j,range) and world.clear_line(rows(),points[i],points[j])
    end

    function field.aim(points,players,actor,range)
        local from=points[actor]
        if not from or not players[actor] or not players[actor].alive then return nil end
        local best,distance=nil,range
        local obstacles=rows()
        for i,to in ipairs(points) do
            if i~=actor and players[i] and players[i].alive
                and base.aim({from,to},{players[actor],players[i]},1,distance)
                and world.clear_line(obstacles,from,to) then
                local d=((to.x-from.x)^2+(to.z-from.z)^2)^.5
                if not best or d<distance then best,distance=i,d end
            end
        end
        return best
    end

    function field.bot_step(positions,players,dt,t,maf,emp,memory,humans)
        local before={}
        for id,p in ipairs(positions) do before[id]={x=p.x,z=p.z} end
        base.bot_step(positions,players,dt,t,maf,emp,memory,humans)
        local objects=rows()
        for id,p in ipairs(positions) do
            if not humans or not humans[id] then world.block_move(before[id],p,objects) end
        end
    end

    function field.light_reach(x,z,dx,dz,distance)
        local base_length=base.light_reach(x,z,dx,dz,distance)
        local from,obstacles={x=x,z=z},rows()
        if world.clear_line(obstacles,from,{x=x+dx*base_length,z=z+dz*base_length}) then return base_length end
        local lo,hi=0,base_length
        for _=1,6 do
            local mid=(lo+hi)*.5
            if world.clear_line(obstacles,from,{x=x+dx*mid,z=z+dz*mid}) then lo=mid else hi=mid end
        end
        return math.max(.25,lo)
    end

    return field
end

return ObjectField
