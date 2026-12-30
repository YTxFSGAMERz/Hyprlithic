-- Hyprlithic Liquid Glass Dock layer rules
do
    local dock_rules = (os.getenv("HOME") or "") .. "/.config/hypr/hyprlithic-dock.lua"
    local f = io.open(dock_rules, "r")
    if f then
        f:close()
        dofile(dock_rules)
    end
end
