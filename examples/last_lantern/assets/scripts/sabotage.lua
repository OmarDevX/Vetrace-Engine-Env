-- Saboteur corruption from locked doors. A map with many doors pays less per
-- door so a lock run can't flood the Veil bar: each first lock of a door in a
-- night is worth BUDGET/doors, held between MIN and MAX, and door locks add at
-- most NIGHT_CAP per night. Lockers and closets trap guests but add nothing.
local Sabotage = { BUDGET=15, MIN=.5, MAX=2, NIGHT_CAP=15, DEEP_ROT_SCALE=1.5 }

local function finite(n) return type(n)=="number" and n==n and math.abs(n)<math.huge end

function Sabotage.new() return { day=nil, total=0 } end

-- Half-percent steps keep the HUD readable.
function Sabotage.door_credit(doors, deep_rot)
    if not finite(doors) or doors<1 then return 0 end
    local credit=math.max(Sabotage.MIN,math.min(Sabotage.MAX,Sabotage.BUDGET/doors))
    if deep_rot then credit=credit*Sabotage.DEEP_ROT_SCALE end
    return math.floor(credit*2+.5)/2
end

function Sabotage.award(s, day, doors, deep_rot)
    if s.day~=day then s.day,s.total=day,0 end
    local credit=math.min(Sabotage.door_credit(doors,deep_rot),Sabotage.NIGHT_CAP-s.total)
    if credit<=0 then return 0 end
    s.total=s.total+credit
    return credit
end

-- A Janitor's unlock takes the credit back and frees that much of the cap.
function Sabotage.refund(s, day, credit)
    if s.day==day and finite(credit) then s.total=math.max(0,s.total-credit) end
end

return Sabotage
