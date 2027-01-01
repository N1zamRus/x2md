-- Recognize a run of checkbox-prefixed paragraphs as a task list.
local markers = { ["☑"] = "☒", ["☒"] = "☒", ["☐"] = "☐" }

local function task_marker(block)
  if block.t ~= "Para" then
    return nil
  end
  local inlines = block.content
  if #inlines < 3 or inlines[1].t ~= "Str" or inlines[2].t ~= "Space" then
    return nil
  end
  return markers[inlines[1].text]
end

function Pandoc(document)
  local blocks = pandoc.List()
  local first = 1
  while first <= #document.blocks do
    local last = first
    while last <= #document.blocks and task_marker(document.blocks[last]) do
      last = last + 1
    end
    if last - first >= 2 then
      local items = pandoc.List()
      for index = first, last - 1 do
        local block = document.blocks[index]
        local inlines = pandoc.List({pandoc.Str(task_marker(block)), pandoc.Space()})
        for inline_index = 3, #block.content do
          inlines:insert(block.content[inline_index])
        end
        items:insert({pandoc.Plain(inlines)})
      end
      blocks:insert(pandoc.BulletList(items))
      first = last
    else
      blocks:insert(document.blocks[first])
      first = first + 1
    end
  end
  document.blocks = blocks
  return document
end
