-- Запуск игры по названию: один проход по appmanifest_*.acf в steamapps.
-- Папки steamapps: STEAMAPPS_ROOT, steamapps_path.txt, libraryfolders.vdf, D:/SteamLibrary/steamapps.
-- Из манифестов строится карта ключей (слова из name/installdir) → steam://rungameid/…;
-- game_launch_paths.txt только переопределяет автоматику.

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

--- Из libraryfolders.vdf: все "path" → .../steamapps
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
          jarvis.log("info", "launch_game: using libraryfolders.vdf at " .. p)
          return steamapps_from_vdf(c)
        end
      end
    end
  end
  return {}
end

--- Несколько строк в steamapps_path.txt (путь к steamapps на строку), строки с # — комментарии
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

--- Собирает уникальные существующие каталоги steamapps
local function collect_steamapps_roots()
  local out = {}
  local seen = {}

  local function add(r)
    local rp = norm_path(r)
    if rp == "" or seen[rp] then return end
    if jarvis.fs.is_dir(rp) then
      seen[rp] = true
      out[#out + 1] = rp
      jarvis.log("info", "launch_game: steamapps root = " .. rp)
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

-- Короткие имена (рус./англ.) → подстрока для поиска в name/installdir из Steam (на английском).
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

--- Явные цели запуска: game_launch_paths.txt, строки «ключ = значение».
--- Значение: steam://rungameid/…, путь к .exe / .lnk, или любой аргумент для cmd start "" …
local function load_game_paths()
  local t = {}
  local ok, txt = pcall(function()
    return jarvis.fs.read("game_launch_paths.txt")
  end)
  if not ok or not txt then
    return t
  end
  for line in txt:gmatch("[^\r\n]+") do
    local ln = trim(line)
    if ln ~= "" and not ln:match("^#") then
      local k, v = ln:match("^([^=]+)=(.*)$")
      if k and v then
        t[lower(trim(k))] = trim(v)
      end
    end
  end
  return t
end

local function path_from_map(paths, needles)
  for _, n in ipairs(needles) do
    local key = lower(trim(n))
    local p = paths[key]
    if p and trim(p) ~= "" then
      return trim(p)
    end
  end
  return nil
end

--- Ручные пути перекрывают автоматическую карту из манифестов.
local function merge_paths(auto_map, file_map)
  local m = {}
  for k, v in pairs(auto_map) do
    m[k] = v
  end
  for k, v in pairs(file_map) do
    m[k] = v
  end
  return m
end

--- Все appmanifest в переданных корнях steamapps (без дубликатов по appid).
local function scan_manifest_records(roots)
  local out = {}
  local seen_id = {}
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
              if rec and rec.appid and not seen_id[rec.appid] then
                seen_id[rec.appid] = true
                out[#out + 1] = rec
              end
            end
          end
        end
      end
    end
  end
  return out
end

--- Ключи из installdir / name → steam://rungameid/… (для path_from_map по needles).
local function build_auto_steam_map(records)
  local out = {}
  local function add_keys(rec, url)
    local name = rec.name or ""
    local idir = rec.installdir or ""
    local n = lower(trim(name))
    local d = lower(trim(idir))
    local function add_words(s)
      local t = s:gsub("%-", " ")
      for w in t:gmatch("[%w_]+") do
        if #w >= 2 then
          out[w] = url
        end
      end
      local slug = s:gsub("%s+", ""):gsub("%-", "")
      if #slug >= 3 then
        out[slug] = url
      end
    end
    if d ~= "" then
      out[d] = url
      out[d:gsub("%s+", "")] = url
      add_words(d)
    end
    if n ~= "" then
      out[n] = url
      add_words(n)
    end
  end
  for _, rec in ipairs(records) do
    add_keys(rec, "steam://rungameid/" .. rec.appid)
  end
  return out
end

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

--- Без GLiNER слот пустой: из всей фразы убираем глагол, остаётся «доту» и т.п.
local function clean_game_query(raw)
  local p = trim(lower(raw))
  local patterns = {
    "^перезапустить%s+игру%s+",
    "^перезапусти%s+игру%s+",
    "^запустить%s+игру%s+",
    "^запусти%s+игру%s+",
    "^включи%s+игру%s+",
    "^закрыть%s+игру%s+",
    "^закрой%s+игру%s+",
    "^выключи%s+игру%s+",
    "^заверши%s+игру%s+",
    "^убей%s+игру%s+",
    "^перезапустить%s+",
    "^перезапусти%s+",
    "^запустить%s+",
    "^запусти%s+",
    "^включи%s+",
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
local query = ""
local slots = jarvis.context.slots or {}
if type(slots.game) == "string" then
  query = trim(slots.game)
end
if query == "" then
  query = trim(jarvis.context.phrase or "")
end
query = clean_game_query(query)

if query == "" then
  jarvis.log("warn", "launch_game: empty game name")
  local t = lang == "ru" and "Игра" or "Game"
  local m = lang == "ru" and "Укажи название игры (как в папке или в Steam)." or "Say which game to launch."
  jarvis.system.notify(t, m)
  jarvis.audio.play_error()
  return { chain = false }
end

jarvis.log("info", "launch_game: query = " .. query)

local needles = build_needles(query)
if #needles == 0 then
  jarvis.system.notify(
    lang == "ru" and "Игра" or "Game",
    lang == "ru" and "Слишком короткое название." or "Name too short."
  )
  jarvis.audio.play_error()
  return { chain = false }
end

local roots = collect_steamapps_roots()
local records = scan_manifest_records(roots)
local auto_map = build_auto_steam_map(records)
local merged_paths = merge_paths(auto_map, load_game_paths())
local mapped = path_from_map(merged_paths, needles)

if mapped then
  jarvis.log("info", "launch_game: resolved -> " .. mapped)
  local ok = jarvis.system.open(mapped)
  if ok then
    jarvis.system.notify(
      lang == "ru" and "Запуск" or "Launch",
      mapped
    )
    jarvis.audio.play_ok()
  else
    jarvis.audio.play_error()
  end
  return { chain = false }
end

if #roots == 0 then
  jarvis.log("error", "launch_game: no steamapps folders found")
  local m = lang == "ru" and "Не найдена папка Steam (steamapps). Укажи STEAMAPPS_ROOT или путь в steamapps_path.txt." or "No Steam library (steamapps) found. Set STEAMAPPS_ROOT or steamapps_path.txt."
  jarvis.system.notify("Steam", m)
  jarvis.audio.play_error()
  return { chain = false }
end

if #records == 0 then
  jarvis.log("warn", "launch_game: no appmanifest_*.acf in steamapps")
  jarvis.audio.play_not_found()
  return { chain = false }
end

jarvis.log("info", "launch_game: indexed " .. #records .. " Steam app(s), fuzzy fallback for query")

local best = nil
local best_score = 0

for _, rec in ipairs(records) do
  local sc = match_score(needles, rec)
  if sc > best_score then
    best_score = sc
    best = rec
  end
end

if not best or best_score < 50 then
  jarvis.log("warn", "launch_game: no match for: " .. query)
  jarvis.audio.play_not_found()
  return { chain = false }
end

local url = "steam://rungameid/" .. best.appid
jarvis.log("info", "launch_game: " .. url .. " (" .. (best.name or "") .. ")")

local ok = jarvis.system.open(url)
if ok then
  local title = lang == "ru" and "Steam" or "Steam"
  local msg = best.name or best.installdir or best.appid
  jarvis.system.notify(title, msg)
  jarvis.audio.play_ok()
else
  jarvis.audio.play_error()
end

return { chain = false }
