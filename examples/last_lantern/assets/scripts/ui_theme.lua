-- Last Lantern's interface colours, shared by the main menu, the match HUD
-- and the tools that author their widgets.
local Theme = {
    CREAM = { .95, .91, .83 },   -- headings and body text
    AMBER = { .96, .68, .33 },   -- accents, kickers and selection
    MUTED = { .66, .72, .74 },   -- secondary text
    DIM = { .40, .44, .47 },     -- disabled text and footers
    MINT = { .55, .85, .78 },    -- aim and target readouts
    CLUE = { .91, .77, .57 },    -- private evidence
    INK = { .035, .045, .06 },   -- panel backgrounds
    FILL = { .09, .12, .15 },    -- button fill
    FOCUS = { .16, .19, .22 },   -- keyboard focus
    GOLD = { .55, .32, .14 },    -- primary action fill
    EDGE = { .30, .36, .40 },    -- button borders
    -- Button fills per faction.
    TONES = { Town = { .08, .21, .23 }, Mafia = { .27, .09, .09 }, Veil = { .19, .11, .28 }, Neutral = { .26, .20, .07 } },
    -- Text colours per faction.
    INKS = { Town = { .48, .84, .80 }, Mafia = { .95, .45, .42 }, Veil = { .76, .60, .96 }, Neutral = { .95, .80, .42 } },
}

return Theme
