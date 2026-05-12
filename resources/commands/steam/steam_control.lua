-- steam_gaming_mode | steam_close_game | steam_restart_game
-- Полный sandbox: system.exec + чтение библиотеки Steam.

local function trim(s)
  if not s then return "" end
  return (s:gsub("^%s+", ""):gsub("%s+$", ""))
end

local function lower(s)
  if not s then return "" end
  return s:lower()
end

local function norm_path(s)
  return trim(s):gsub("\\", "/"):gsub("/+$", "")
end

local function parse_acf(content)
  local appid = content:match('"appid"%s+"(%d+)"')
  if not appid then return nil end
  local name = content:match('"name"%s+"([^"]*)"')
  local installdir = content:match('"installdir"%s+"([^"]*)"')
  return {
    appid = appid,
    name = name or "",
    installdir = installdir or "",
  }
end

local function steamapps_from_vdf(content)
  local roots = {}
  if not content then return roots end
  for p in content:gmatch('"path"%s+"([^"]+)"') do
    local path = norm_path(p)
    if path ~= "" then
      roots[#roots + 1] = path .. "/steamapps"
    end
  end
  return roots
end

local function read_file_abs(path)
  local ok, txt = pcall(function()
    return jarvis.fs.read(path)
  end)
  if ok then return txt end
  return nil
end

local function discover_libraryfolders_vdf()
  local candidates = {}
  local function push(p)
    local rp = norm_path(p)
    if rp ~= "" then
      candidates[#candidates + 1] = rp
    end
  end

  local steam_root = jarvis.system.env("STEAM_ROOT")
    or jarvis.system.env("STEAMPATH")
    or jarvis.system.env("SteamPath")
    or jarvis.system.env("SteamExe")
  if steam_root then
    steam_root = trim(steam_root)
    if steam_root:lower():match("steam%.exe$") then
      steam_root = steam_root:gsub("[^/\\]+$", ""):gsub("[/\\]+$", "")
    end
    steam_root = norm_path(steam_root)
    push(steam_root .. "/config/libraryfolders.vdf")
  end

  push("C:/Program Files (x86)/Steam/config/libraryfolders.vdf")
  push("C:/Program Files/Steam/config/libraryfolders.vdf")

  local seen = {}
  for _, p in ipairs(candidates) do
    if not seen[p] then
      seen[p] = true
      if jarvis.fs.exists(p) then
        local c = read_file_abs(p)
        if c then
          return steamapps_from_vdf(c)
        end
      end
    end
  end
  return {}
end

local function roots_from_config_file()
  local roots = {}
  local ok, txt = pcall(function()
    return jarvis.fs.read("steamapps_path.txt")
  end)
  if not ok or not txt then return roots end
  for line in txt:gmatch("[^\r\n]+") do
    local ln = trim(line)
    if ln ~= "" and not ln:match("^#") then
      roots[#roots + 1] = norm_path(ln)
    end
  end
  return roots
end

local function collect_steamapps_roots()
  local out = {}
  local seen = {}

  local function add(r)
    local rp = norm_path(r)
    if rp == "" or seen[rp] then return end
    if jarvis.fs.is_dir(rp) then
      seen[rp] = true
      out[#out + 1] = rp
    end
  end

  local env = jarvis.system.env("STEAMAPPS_ROOT")
  if env and trim(env) ~= "" then
    add(env)
    if #out > 0 then
      return out
    end
  end

  for _, r in ipairs(roots_from_config_file()) do
    add(r)
  end
  for _, r in ipairs(discover_libraryfolders_vdf()) do
    add(r)
  end
  add("D:/SteamLibrary/steamapps")

  return out
end

local BUILTIN_ALIASES = {
  ["дота"] = "dota",
  ["доту"] = "dota",
  ["доте"] = "dota",
  ["дотой"] = "dota",
  ["дотку"] = "dota",
  ["дату"] = "dota",
  ["дата"] = "dota",
  ["кс"] = "counter-strike",
  ["кс2"] = "cs2",
  ["кс го"] = "counter-strike",
  ["контра"] = "counter-strike",
  ["контру"] = "counter-strike",
  ["тф"] = "team fortress",
  ["тф2"] = "tf2",
  ["тим фортрес"] = "team fortress",
  ["раст"] = "rust",
  ["ржа"] = "rust",
  ["пабг"] = "pubg",
  ["пабджи"] = "pubg",
  ["гта"] = "gta",
  ["витчер"] = "witcher",
  ["ведьмак"] = "witcher",
  ["майн"] = "minecraft",
  ["майнкрафт"] = "minecraft",
  ["cs"] = "counter-strike",
  ["cs2"] = "cs2",
  ["dota"] = "dota",
  ["tf2"] = "tf2",
  ["rust"] = "rust",
}

local function load_file_aliases()
  local t = {}
  local ok, txt = pcall(function()
    return jarvis.fs.read("game_aliases.txt")
  end)
  if not ok or not txt then
    return t
  end
  for line in txt:gmatch("[^\r\n]+") do
    local ln = trim(line)
    if ln ~= "" and not ln:match("^#") then
      local k, v = ln:match("^([^=]+)=(.+)$")
      if k and v then
        t[lower(trim(k))] = trim(v)
      end
    end
  end
  return t
end

local FILE_ALIASES = load_file_aliases()

local function utf8_len(s)
  if not s then
    return 0
  end
  if utf8 and utf8.len then
    return utf8.len(s)
  end
  return #s
end

local function build_needles(raw)
  local low = lower(trim(raw))
  local needles = {}
  local seen = {}

  local function push(s)
    s = trim(lower(s))
    if s == "" or seen[s] then
      return
    end
    if utf8_len(s) < 2 then
      return
    end
    seen[s] = true
    needles[#needles + 1] = s
  end

  local exp = BUILTIN_ALIASES[low] or FILE_ALIASES[low]
  if exp then
    push(exp)
  end
  push(low)
  return needles
end

local function match_one(q, rec)
  local nl = lower(rec.name)
  local il = lower(rec.installdir)
  if q == "" or utf8_len(q) < 2 then
    return 0
  end
  if q == il or q == nl then
    return 100
  end
  if string.find(il, q, 1, true) or string.find(nl, q, 1, true) then
    return 80
  end
  if string.sub(il, 1, #q) == q or string.sub(nl, 1, #q) == q then
    return 70
  end
  local blob = nl .. " " .. il
  for word in blob:gmatch("[%w_]+") do
    local p = lower(word)
    if utf8_len(q) >= 3 and p == q then
      return 75
    end
    if utf8_len(q) >= 3 and #p >= #q and string.sub(p, 1, #q) == q then
      return 68
    end
  end
  return 0
end

local function match_score(needles, rec)
  local max_s = 0
  for _, q in ipairs(needles) do
    local s = match_one(q, rec)
    if s > max_s then
      max_s = s
    end
  end
  return max_s
end

--- Возвращает rec, score, steamapps_root (для пути common/installdir)
local function find_game(query)
  local needles = build_needles(query)
  if #needles == 0 then
    return nil, 0, nil
  end
  local roots = collect_steamapps_roots()
  if #roots == 0 then
    return nil, 0, nil
  end
  local best, best_score, best_root = nil, 0, nil
  for _, root in ipairs(roots) do
    local list = jarvis.fs.list(root)
    if list then
      for _, entry in pairs(list) do
        if type(entry) == "table" and entry.name and entry.is_file then
          local n = entry.name
          if n:match("^appmanifest_%d+%.acf$") then
            local ok_read, content = pcall(function()
              return jarvis.fs.read(entry.path)
            end)
            if ok_read and content then
              local rec = parse_acf(content)
              if rec then
                local sc = match_score(needles, rec)
                if sc > best_score then
                  best_score = sc
                  best = rec
                  best_root = root
                end
              end
            end
          end
        end
      end
    end
  end
  return best, best_score, best_root
end

local function win_path_join(root, installdir)
  root = norm_path(root)
  installdir = installdir:gsub("/", "\\"):gsub("\\+$", "")
  return root:gsub("/", "\\") .. "\\common\\" .. installdir
end

--- Возвращает ok, exit_code (0 = успех; 2 = в close_game.ps1 не найдено процессов под папкой игры).
local function run_powershell_file(script_path, arg_suffix)
  arg_suffix = arg_suffix or ""
  local cmd = string.format(
    'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "%s"%s',
    script_path:gsub("/", "\\"),
    arg_suffix
  )
  jarvis.log("info", "steam_control exec: " .. cmd)
  local r = jarvis.system.exec(cmd)
  local code = -1
  if r and r.code ~= nil then
    code = tonumber(r.code) or -1
  end
  if r and r.stderr and r.stderr ~= "" then
    jarvis.log("warn", "PS stderr: " .. r.stderr)
  end
  if r and r.success then
    return true, code
  end
  return false, code
end

local function clean_game_query(raw)
  local p = trim(lower(raw))
  local patterns = {
    "^перезапустить%s+игру%s+",
    "^перезапусти%s+игру%s+",
    "^запустить%s+игру%s+",
    "^запусти%s+игру%s+",
    "^закрыть%s+игру%s+",
    "^закрой%s+игру%s+",
    "^выключи%s+игру%s+",
    "^заверши%s+игру%s+",
    "^убей%s+игру%s+",
    "^перезапустить%s+",
    "^перезапусти%s+",
    "^запустить%s+",
    "^запусти%s+",
    "^закрыть%s+",
    "^закрой%s+",
    "^выключи%s+",
    "^открыть%s+",
    "^открой%s+",
    "^ребут%s+",
    "^заверши%s+",
  }
  for _, pat in ipairs(patterns) do
    local np, n = p:gsub(pat, "")
    if n > 0 then
      return trim(np)
    end
  end
  return trim(raw)
end

local lang = jarvis.context.language or "en"
local cid = jarvis.context.command_id or ""

-- === Игровой режим: закрыть лишнее + Big Picture ===
if cid == "steam_gaming_mode" then
  local base = jarvis.context.command_path or ""
  if base == "" then
    jarvis.audio.play_error()
    return { chain = false }
  end
  local ps1 = base:gsub("/", "\\") .. "\\gaming_mode.ps1"
  if not jarvis.fs.exists(ps1) then
    jarvis.log("error", "gaming_mode.ps1 not found: " .. ps1)
    jarvis.audio.play_error()
    return { chain = false }
  end
  run_powershell_file(ps1, "")
  jarvis.sleep(800)
  if jarvis.system.open("steam://open/bigpicture") then
    local t = lang == "ru" and "Игровой режим" or "Game mode"
    local m = lang == "ru" and "Big Picture, лишние окна закрыты." or "Big Picture, other windows closed."
    jarvis.system.notify(t, m)
    jarvis.audio.play_ok()
  else
    jarvis.audio.play_error()
  end
  return { chain = false }
end

-- === Закрыть / перезапустить игру (нужен слот game) ===
-- Отдельные id (как game_launch_*): фиксированное имя для поиска в библиотеке Steam
local PRESET_CLOSE_QUERY = {
  game_close_cs2 = "cs2",
  game_close_dota2 = "dota",
  game_close_tf2 = "tf2",
  game_close_rust = "rust",
}

local query = ""
local slots = jarvis.context.slots or {}
if type(slots.game) == "string" then
  query = trim(slots.game)
end
if query == "" then
  query = trim(jarvis.context.phrase or "")
end

local preset_close = PRESET_CLOSE_QUERY[cid]
if preset_close then
  query = preset_close
else
  query = clean_game_query(query)
end

if cid == "steam_close_game" or cid == "steam_restart_game" or preset_close then
  if query == "" then
    local m = lang == "ru" and "Какую игру? Например: закрой игру киберпанк." or "Which game? E.g. close game cyberpunk."
    jarvis.system.notify("Steam", m)
    jarvis.audio.play_error()
    return { chain = false }
  end

  local best, sc, steam_root = find_game(query)
  if not best or sc < 50 or not steam_root then
    jarvis.audio.play_not_found()
    return { chain = false }
  end

  local game_root = win_path_join(steam_root, best.installdir)
  jarvis.log("info", "steam_control game folder: " .. game_root)

  if not jarvis.fs.is_dir(game_root) then
    jarvis.log("warn", "install dir missing: " .. game_root)
    jarvis.audio.play_error()
    return { chain = false }
  end

  local base = jarvis.context.command_path or ""
  local ps_close = base:gsub("/", "\\") .. "\\close_game.ps1"
  if not jarvis.fs.exists(ps_close) then
    jarvis.audio.play_error()
    return { chain = false }
  end

  local esc = game_root:gsub('"', '`"')
  local arg = string.format(' -GameRoot "%s"', esc)

  if cid ~= "steam_restart_game" then
    local ok, ps_code = run_powershell_file(ps_close, arg)
    if not ok then
      if ps_code == 2 then
        jarvis.audio.play_not_found()
      else
        jarvis.audio.play_error()
      end
      return { chain = false }
    end
    jarvis.system.notify(
      lang == "ru" and "Игра" or "Game",
      best.name or best.installdir
    )
    jarvis.audio.play_ok()
    return { chain = false }
  end

  -- restart
  local ok_close, ps_code = run_powershell_file(ps_close, arg)
  if not ok_close then
    if ps_code == 2 then
      jarvis.audio.play_not_found()
    else
      jarvis.audio.play_error()
    end
    return { chain = false }
  end
  jarvis.sleep(2500)
  local url = "steam://rungameid/" .. best.appid
  if jarvis.system.open(url) then
    jarvis.system.notify(
      lang == "ru" and "Перезапуск" or "Restart",
      best.name or best.installdir
    )
    jarvis.audio.play_ok()
  else
    jarvis.audio.play_error()
  end
  return { chain = false }
end

jarvis.log("warn", "steam_control: unknown command_id " .. tostring(cid))
jarvis.audio.play_error()
return { chain = false }
