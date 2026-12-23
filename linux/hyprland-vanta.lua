-- Optional standalone integration; include explicitly in your own Hyprland >=0.57 Lua config.
-- Chrome windows get client fullscreen without taking the entire output.
-- This affects normal Chrome windows of the session, not a separate browser binary.
hl.window_rule({name="vanta-chrome-content", match={class="^(google-chrome|google-chrome-stable)$",initial_title=".*Google Chrome.*"}, tile=true, fullscreen_state="0 2", sync_fullscreen=false})
