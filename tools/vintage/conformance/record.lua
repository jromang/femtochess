-- Runs single instructions on one of MAME's processors and writes down what each did.
-- record.py starts it, writes the cases it reads and turns what it writes into vectors.
--
-- The processor's address spaces are replaced by a table: a read gives what the case put there, or
-- else a byte made from the address and the case's number, which is written down. No byte of the
-- machine's own ROM is ever read by the processor under test, nor reaches the vectors.

local cpu = manager.machine.devices[os.getenv("RECORD_CPU")]
local input = assert(io.open(os.getenv("RECORD_IN"), "r"))
local output = assert(io.open(os.getenv("RECORD_OUT"), "w"))
output:setvbuf("line")
-- What a processor that keeps the next opcode reads on its way to a case: a no-operation.
local filler = tonumber(os.getenv("RECORD_FILLER"))
local clock = tonumber(os.getenv("RECORD_CLOCK"))

local phase, left, started = "idle", 0, nil
local case           -- the case under way
local memory = {}    -- memory[space][address]: the bytes (or words) there now
local reads = {}     -- in order: {space, address, value} at the first read of each place
local seen = {}      -- seen[space][address]: read or written already
local writes = {}    -- writes[space][address] = value
local logging = false

local function made_up(space, address)
  -- An xorshift of the address, the space and the case: the same on every run.
  local x = (address * 0x9E3779B1 + case.seed * 0x85EBCA77 + #space * 0x1003F) & 0xFFFFFFFF
  x = x ~ (x >> 15)
  x = (x * 0x2C1B3C6D) & 0xFFFFFFFF
  x = x ~ (x >> 12)
  return x
end

-- Global, as `Periodic`: Lua would otherwise collect the taps, which MAME then removes.
Taps = {}
local function watch(name, space)
  memory[name], writes[name], seen[name] = {}, {}, {}
  local unit = space.shift < 0 and 1 or (space.data_width // 8)
  local bits = space.shift < 0 and space.data_width or 8
  local lane_mask = (1 << bits) - 1
  local big = space.endianness == "big"
  local function shift_of(lane)
    return (big and unit - 1 - lane or lane) * bits
  end
  local function each(offset, mask, act)
    for lane = 0, unit - 1 do
      local shift = shift_of(lane)
      if (mask >> shift) & lane_mask ~= 0 then
        act(offset + lane, shift)
      end
    end
  end
  local function read(offset, data, mask)
    if not case then return data end
    local value = data
    each(offset, mask, function(address, shift)
      local byte = memory[name][address]
      if phase == "filling" then
        value = (value & ~(lane_mask << shift)) | (filler << shift)
        return
      end
      if not byte then
        byte = made_up(name, address) & (case.masks[name] or lane_mask)
        memory[name][address] = byte
      end
      if not seen[name][address] then
        seen[name][address] = true
        reads[#reads + 1] = { name, address, byte }
      end
      value = (value & ~(lane_mask << shift)) | (byte << shift)
    end)
    return value
  end
  local function write(offset, data, mask)
    if not case or not logging then return end
    each(offset, mask, function(address, shift)
      local byte = (data >> shift) & lane_mask
      if not seen[name][address] then
        -- What was there, so that a write that is missing shows.
        local before = memory[name][address] or made_up(name, address) & (case.masks[name] or lane_mask)
        reads[#reads + 1] = { name, address, before }
      end
      memory[name][address], writes[name][address] = byte, byte
      seen[name][address] = true
    end)
  end
  local last = space.address_mask
  Taps[#Taps + 1] = space:install_read_tap(0, last, "record read " .. name, read)
  Taps[#Taps + 1] = space:install_write_tap(0, last, "record write " .. name, write)
end

-- The spaces whose memory the processor reaches without its bus, and their lengths.
local inside = {}
for name, size in os.getenv("RECORD_INSIDE"):gmatch("([^,=]+)=(%d+)") do
  inside[name] = tonumber(size)
end

for name in os.getenv("RECORD_SPACES"):gmatch("[^,]+") do
  if inside[name] then
    memory[name], writes[name], seen[name] = {}, {}, {}
  else
    watch(name, assert(cpu.spaces[name], name))
  end
end

local function next_case()
  local new = { registers = {}, lead = {}, masks = {} }
  for name in pairs(memory) do
    memory[name], writes[name], seen[name] = {}, {}, {}
  end
  reads = {}
  for line in input:lines() do
    local kind, rest = line:sub(1, 1), line:sub(3)
    if kind == "C" then
      local seed, steps, name = rest:match("^(%d+) (%d+) (.*)$")
      new.seed, new.steps, new.name = tonumber(seed), tonumber(steps), name
    elseif kind == "R" or kind == "L" then
      local name, value = rest:match("^(%S+) (%d+)$")
      local list = kind == "R" and new.registers or new.lead
      list[#list + 1] = { name, tonumber(value) }
    elseif kind == "M" then
      local space, address, value = rest:match("^(%S+) (%d+) (%d+)$")
      memory[space][tonumber(address)] = tonumber(value)
    elseif kind == "K" then
      local space, mask = rest:match("^(%S+) (%d+)$")
      new.masks[space] = tonumber(mask)
    elseif kind == "E" then
      return new
    end
  end
  return nil
end

-- MAME's names of a register: a state entry's, or a saved variable's after an @, with its place in
-- an array after a #.
local items = {}
for name in os.getenv("RECORD_ITEMS"):gmatch("[^,]+") do
  local variable, place = name:match("^@([^#]+)#?(%d*)$")
  items[name] = { emu.item((assert(cpu.items["0/" .. variable], name))), tonumber(place) or 0 }
end

local function set(list)
  for _, register in ipairs(list) do
    local item = items[register[1]]
    if item then
      item[1]:write(item[2], register[2])
    else
      cpu.state[register[1]].value = register[2]
    end
  end
end

local function registers()
  local line = {}
  for name, entry in pairs(cpu.state) do
    line[#line + 1] = name .. "=" .. entry.value
  end
  for name, item in pairs(items) do
    line[#line + 1] = name .. "=" .. item[1]:read(item[2])
  end
  return table.concat(line, " ")
end

local function now()
  local time = manager.machine.time
  return time.seconds + time.attoseconds * 1e-18, time.seconds, time.attoseconds
end

local function finish()
  local _, seconds, attoseconds = now()
  local clocks = ((seconds - started[1]) + (attoseconds - started[2]) * 1e-18) * clock
  output:write("F ", registers(), "\n", string.format("T %.3f\n", clocks))
  for name, size in pairs(inside) do
    for address = 0, size - 1 do
      local byte = cpu.spaces[name]:read_u8(address)
      if byte ~= (memory[name][address] or 0) then writes[name][address] = byte end
    end
  end
  for _, read in ipairs(reads) do
    output:write(string.format("M %s %d %d\n", read[1], read[2], read[3]))
  end
  for name, bytes in pairs(writes) do
    for address, value in pairs(bytes) do
      output:write(string.format("W %s %d %d\n", name, address, value))
    end
  end
  output:write("E\n")
end

local function begin()
  case = next_case()
  if not case then
    output:close()
    os.exit(0)
  end
  output:write("C ", case.name, "\n")
  if filler then
    -- What was kept runs, whatever it is, and a no-operation is read.
    phase, left = "filling", 1
  elseif #case.lead > 0 then
    -- An instruction before the case's, for what no register shows.
    set(case.lead)
    phase, left = "lead", 1
  else
    phase, left = "lead", 0
  end
end

-- MAME calls this each time the processor stops between two instructions, and at each frame.
Periodic = emu.register_periodic(function()
  if manager.machine.debugger.execution_state ~= "stop" then return end
  if phase == "running" and left == 0 then
    logging = false
    finish()
    phase = "idle"
  end
  if phase == "idle" then
    begin()
  end
  if phase == "filling" and left == 0 then
    set(case.lead)
    phase, left = "lead", 1
  end
  if phase == "lead" and left == 0 then
    for name, size in pairs(inside) do
      for address = 0, size - 1 do
        cpu.spaces[name]:write_u8(address, memory[name][address] or 0)
      end
    end
    set(case.registers)
    output:write("I ", registers(), "\n")
    local _, seconds, attoseconds = now()
    started = { seconds, attoseconds }
    logging = true
    phase, left = "running", case.steps
  end
  left = left - 1
  cpu.debug:step(1)
end)

manager.machine.debugger.execution_state = "stop"
