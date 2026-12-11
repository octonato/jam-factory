local TERMINAL = "com.superlogical.terminal"

local records = {}

for _, session in ipairs(rex.call("session.list").sessions or {}) do
  if session.label ~= nil and session.label ~= "" then
    local blocks = rex.call("session.list_blocks", { session_id = session.session_id })

    if blocks then
      for _, block in ipairs(blocks.blocks or {}) do
        if block.creator_name == TERMINAL and block.block_id ~= nil then
          local status = rex.call("block.method", {
            session_id = session.session_id,
            block_id = block.block_id,
            method = "program_status",
          })

          if status then
            for _, record in ipairs(status.records or {}) do
              table.insert(records, {
                label = session.label,
                state = record.state,
                app = record.effective_app,
                owner = record.owner and record.owner.name,
              })
            end
          end
        end
      end
    end
  end
end

return { records = records }
