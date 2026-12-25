# Agent session formats (tool calls) — fixture notes

Fixtures in this folder were recorded on 2026-12-24 by running the real CLIs in Docker
(`node:22-bookworm`, user `proj`, `HOME=/home/proj`, toy project in `/work`) against a fake
model server that answered with scripted tool calls. All content is made up. After recording,
the files were only trimmed: no records were invented or reordered.

| File | CLI | Store it comes from |
|---|---|---|
| `claude.jsonl` | Claude Code 2.1.358 | `~/.claude/projects/<cwd with / → ->/<session-uuid>.jsonl` |
| `codex.jsonl` | Codex CLI 0.180.0 (model `gpt-5.5`, so `apply_patch` is a custom tool) | `~/.codex/sessions/YYYY/MM/DD/rollout-<ts>-<thread-id>.jsonl` |
| `gemini.jsonl` | Gemini CLI 0.74.1 | `~/.gemini/tmp/<project-slug>/chats/session-<ts>-<id8>.jsonl` |
| `opencode.sql` | OpenCode 1.19.6 | `~/.local/share/opencode/opencode.db`, tables `session`, `message`, `part` |

Every fixture holds one session with the same script:

1. A user prompt. In Claude, Codex and OpenCode it carries a 1×1 PNG.
2. Thinking or reasoning.
3. Shell `ls && python3 hello.py` (exit 0).
4. A read of `hello.py`.
5. An edit of `hello.py`, so a diff is recorded.
6. A new file `NOTES.md`.
7. Shell `python3 test_greet.py`, which exits with code 2.
8. The final text.

Then, in the same session:

- **Claude:** `/compact`, then a turn that is interrupted while `sleep 30` runs.
- **Codex:** a turn interrupted with SIGINT while `sleep 30` runs, then a turn with automatic compaction and the answer "You're welcome."
- **Gemini:** a turn interrupted with SIGINT while `sleep 30` runs, then a compression (`/compress`), then "THANKS".
- **OpenCode:** a manual compaction (`POST /session/:id/summarize`), then a turn aborted with `POST /session/:id/abort` while `sleep 30` runs.

What was trimmed:

- **Claude:** the lines `api-request*`, `atis-latch` and `prompt_snapshot`, plus listing and environment attachments (system prompts and tool schemas). `parentUuid` was re-linked across the dropped lines.
- **Codex:** long strings in `session_meta.base_instructions`, `world_state`, the developer message and `compacted.replacement_history`, which end in `…(trimmed for the fixture)`.
- **Gemini, OpenCode:** nothing.

---

## Claude Code (`claude.jsonl`)

One JSON object per line. The conversation is a DAG: `uuid` / `parentUuid`. Use the lines with
`type` ∈ `user`, `assistant`, `system`. Other types are housekeeping you can skip:
`last-prompt`, `call-started`, `tools-used`, `cost-state`, `mode`,
`api-request*`, `atis-latch`, and `attachment` except `queued_command`.

What the person writes while the agent works never becomes a `user` line: `queue-operation` (`enqueue`, `dequeue`, `remove`,
`popAll`) follows the queue, and `attachment` with `type: "queued_command"` is the message once the agent has taken it
(background notices use both, too; see `origin.kind` and `commandMode`). `system` lines with `local_command` hold a command
such as `/cost` and its output, `informational` a notice.
Common fields: `sessionId`, `timestamp`, `cwd`, `version`, `gitBranch`, `isSidechain`, `isMeta`.

- **User text:** `{"type":"user","message":{"role":"user","content":"…"}}`. `content` is a string or an array of `{"type":"text","text"}` blocks.
  - Lines with `isMeta:true` and the strings below are not human input. Classify them as follows:
    - `<command-name>` and `<local-command-stdout|caveat>`: slash-command plumbing.
    - `This session is being continued…`: the compaction summary (see below).
    - `[Request interrupted…`: an interruption.
- **User image:** a content block `{"type":"image","source":{"type":"base64","media_type":"image/png","data":"…"}}`. The line also has `imagePasteIds`. It is followed by an `isMeta:true` user line `[Image: source: <tmp path>]`.
- **Assistant:** `{"type":"assistant","message":{"id":"msg_…","role":"assistant","model","content":[ONE block],"stop_reason","usage"}}`.
  - Claude Code writes **one line per content block**. Several lines share the same `message.id`, and you merge them in file order.
  - Block types:
    - Text: `{"type":"text","text"}`.
    - Thinking: `{"type":"thinking","thinking","signature"}`. `redacted_thinking` may also appear.
    - Tool call: `{"type":"tool_use","id":"toolu_…","name","input":{…}}`.
- **Tool call names and inputs:**
  - `Bash {command, description}`
  - `Read {file_path}`
  - `Edit {file_path, old_string, new_string, replace_all}`
  - `Write {file_path, content}`
- **Tool result:** a `type:"user"` line whose content holds `{"type":"tool_result","tool_use_id":"toolu_…","content":"…","is_error":bool}`. It links to the call by `tool_use_id`, and `sourceToolAssistantUUID` points to the assistant line.
  - The structured result is in the top-level `toolUseResult`:
    - **Bash, success:** `{stdout, stderr, interrupted, isImage, noOutputExpected}`.
    - **Bash, failure:** `is_error:true`. The `content` starts with `Exit code 2\n…`, and `toolUseResult` is a *string* `"Error: Exit code 2\n…"`. The exit code is only available as that text.
    - **Read:** `toolUseResult = {type:"text", file:{filePath, content, numLines, startLine, totalLines}}`. The `tool_result.content` has `N\t` line-number prefixes.
- **Edit diff:** in `toolUseResult` of the result line: `{filePath, oldString, newString, originalFile, structuredPatch:[{oldStart, oldLines, newStart, newLines, lines:[" ctx","-old","+new"]}], userModified, replaceAll}`. The call's `input` also has `old_string` and `new_string`.
- **File write:** the call `input.content` holds the full text. The result `toolUseResult = {type:"create", filePath, content, structuredPatch:[], originalFile:null}` and `toolResultWriteKind:"create"`. When an existing file is overwritten, `type` is `"update"` and `structuredPatch` is filled in. That case is not in the fixture.
- **Compaction:** in this order:
  1. `{"type":"system","subtype":"compact_boundary","parentUuid":null,"logicalParentUuid":<last pre-compact uuid>,"compactMetadata":{trigger:"manual"|"auto",preTokens,postTokens,…}}`.
  2. A user line with `isCompactSummary:true` and `isVisibleInTranscriptOnly:true`. Its content starts with `This session is being continued…` and contains the summary.
  3. User lines for `/compact` (`<command-name>`, `<local-command-stdout>`).
  4. `attachment` lines `compact_file_reference`.
- **Interrupted turn:** if a tool is running, a `tool_result` is written with `is_error:true`, `toolUseResult:"User rejected tool use"`, `toolDenialKind:"user-rejected"` and `toolCallEnded:"stopped_during_run"`. Then a user text line `[Request interrupted by user for tool use]` with `interruptedByCancel:true`. With no tool running, the text is `[Request interrupted by user]`.
- **When lines are written:** user lines are written when the prompt is sent. A `call-started` line (`toolUseId`, `name`, `input`) is written when a tool starts, *before* the assistant lines of that response. All block lines of one API response are written together when the response ends: even the thinking line already carries the final `stop_reason`. The `tool_result` line is written when the tool finishes. Older builds streamed partial snapshots of the same `message.id` with `stop_reason:null`, so merge by id and keep the longest or latest content.
- **Finished or in progress:**
  - **Finished:** the last assistant message has `stop_reason:"end_turn"` and every `tool_use.id` has a `tool_result`.
  - **In progress:** `stop_reason:"tool_use"` with no result yet, a `call-started` without a result, or a user prompt as the last line.
  - There is no explicit turn-end record. A synthetic `model:"<synthetic>"` with `stop_sequence` also ends a turn.

## Codex CLI (`codex.jsonl`)

Each line is `{"timestamp","ordinal","type","payload"}`. The `type` values are:

- `session_meta`: id, cwd, cli_version, base_instructions.
- `turn_context` and `world_state`: settings snapshots.
- `response_item`: the model-visible history, the main source.
- `event_msg`: UI events.
- `token_usage_record`.
- `compacted`.

`payload.internal_chat_message_metadata_passthrough.turn_id` ties items to a turn.

- **User text:** `response_item` with `{type:"message",role:"user",content:[{type:"input_text",text}]}`.
  - Codex also injects user and developer messages: `<environment_context>`, skills, permissions and AGENTS.md. Tell them apart by `internal_chat_message_metadata_passthrough.content_item_kinds`: real input is `["user.text"]`, injected input is for example `["environments.environment_context"]`.
  - Cleaner source: `event_msg` `{type:"item_completed",item:{type:"UserMessage",content:[{type:"text",text}|{type:"local_image",path}]}}`.
- **User image:** in the same user `response_item`, the content is `input_text "<image name=[Image #1] path=\"/work/screenshot.png\">"`, then `{type:"input_image",image_url:"data:image/png;base64,…",detail}`, then `input_text "</image>"`.
- **Assistant text:** `response_item` `{type:"message",role:"assistant",content:[{type:"output_text",text}],phase:"commentary"|"final_answer"}`. It is mirrored as `item_completed` `{type:"AgentMessage",content:[{type:"Text",text}],phase}`.
- **Reasoning:** `response_item` `{type:"reasoning",summary:[{type:"summary_text",text}],content:null,encrypted_content}`. It is mirrored as `item_completed` `{type:"Reasoning",summary_text:[…],raw_content:[]}`.
- **Tool call:**
  - Shell: `response_item` `{type:"function_call",name:"exec_command",arguments:"{\"cmd\":\"…\"}",call_id:"call_…",id}`. `arguments` is a JSON *string*.
  - Patch: `{type:"custom_tool_call",name:"apply_patch",input:"*** Begin Patch…",call_id}`. `input` is freeform text.
  - Codex has no read tool. A read is `exec_command` with `cat`/`sed`, and `item_completed.item.parsed_cmd[].type` is `"read"`.
  - Older rollouts use `function_call` `name:"shell"` with `{"command":[…]}`, and `local_shell_call`.
- **Tool result (model view):** `response_item` `{type:"function_call_output",call_id,output}` or `custom_tool_call_output`. It links by `call_id`.
  - The exec output is a text header followed by the output: `Chunk ID: …\nWall time: …\nProcess exited with code N\nOriginal token count: …\nOutput:\n…`.
  - Patch output: `Exit code: 0\nWall time: …\nOutput:\nSuccess. Updated the following files:\nM hello.py`.
- **Tool result (structured, recommended):**
  - Shell: `event_msg` `item_completed` `{item:{type:"CommandExecution",id:<call_id>,command:[…],cwd,parsed_cmd,status:"completed"|"failed",aggregated_output,exit_code,duration}}`. The failed command has `status:"failed"` and `exit_code:2`.
  - Patch: `{item:{type:"FileChange",id:<call_id>,changes:{"<abs path>":{…}},status,stdout,stderr}}`.
- **Edit diff:** in `FileChange.changes[path] = {type:"update",unified_diff:"@@ …",move_path}`. The raw patch is also in `custom_tool_call.input`.
- **File write:** `FileChange.changes[path] = {type:"add",content:"…"}`. In the patch it is `*** Add File:` with lines prefixed by `+`. A deletion is `type:"delete"`; that case is not in the fixture.
- **Compaction:**
  - A `response_item` assistant message whose `metadata.compaction_output` is `true`. This is the summary model call.
  - A `compacted` line `{message:"<handoff prefix + summary>",replacement_history:[…items that replace the history…]}`.
  - An `event_msg` `item_completed` `{item:{type:"ContextCompaction"}}`.
  - After these, `world_state`, `turn_context` and `thread_settings_applied` are emitted again.
- **Interrupted turn:**
  - The running exec gets `function_call_output` `"…aborted by user"`, and `CommandExecution` has `status:"failed"` and `exit_code:-1`.
  - A user `response_item` `<turn_aborted>…` is added, with `content_item_kinds:["generic.turn_aborted"]`.
  - `event_msg` `{type:"turn_aborted",turn_id,reason:"interrupted"}`.
- **When lines are written:** lines are appended as items finish: `function_call` before the command runs, then `item_completed` and the output when it ends. A turn opens with `event_msg` `task_started` `{turn_id}` and closes with `task_complete` `{turn_id,last_agent_message}` or `turn_aborted`.
- **Finished or in progress:** a turn is in progress while its `task_started` has no matching `task_complete` or `turn_aborted`. A `function_call` without output means a tool is still running.

## Gemini CLI (`gemini.jsonl`)

This is an append-only log of records that are **re-applied by id**. The record kinds are:

- **Session header:** the first line, `{sessionId,projectHash,startTime,lastUpdated,kind:"main"}`.
- **Message record:** `{id,timestamp,type:"user"|"gemini",content,…}`. A later record with the same `id` **replaces** the earlier one.
- **Metadata update:** `{"$set":{lastUpdated|sessionId|summary}}`.
- **Patch:** `{"$patch":{updates:[{id,content?,toolCalls?:[{id,result}]}],removeIds:[…],orderIds?:[…]}}`.
  - `updates` replaces `content` and sets `toolCalls[i].result` by toolCall id.
  - `removeIds` deletes records.
  - `orderIds` reorders them.
- **Rewind:** `{"$rewindTo":id}` drops that record and everything after it.

To parse: fold all lines into an ordered map before rendering.

- **User text:** `{type:"user",content:[{text}],displayContent?:[{text}]}`. `displayContent` is what the human typed. `content` also holds the expanded `@file` text.
  - The first user record is the injected `<session_context>`. Skip it.
  - Records whose content is `functionResponse` parts are tool results, not human input.
- **User image:** *not in the fixture*. The `@/work/screenshot.png` reference was skipped by the CLI ("No files matching…"). Per agentsview, images are parts `{inlineData:{mimeType:"image/png",data}}` or `{fileData:{mimeType,fileUri}}` in the user `content`.
- **Assistant:** `{type:"gemini",content:"text"|[parts],thoughts:[{subject,description,timestamp}],tokens:{input,output,cached,thoughts,tool,total},model,toolCalls?:[…]}`.
  - Thinking is in `thoughts`: the `subject` is the `**bold**` header of the thought text.
  - After a `$patch`, `content` can become the raw part list, for example `[{text,thought:true},{text},{functionCall}]`.
- **Tool call:** an entry in `toolCalls`: `{id:"<name>__<name>_<ms>_<n>",name,args:{…},status,timestamp,displayName,description,renderOutputAsMarkdown,result?,resultDisplay?}`.
  - `status` is one of `validating`, `scheduled`, `executing`, `awaiting_approval`, `success`, `error`, `cancelled`.
  - Tool names and arguments:
    - `run_shell_command {command, description}`
    - `read_file {file_path}`
    - `replace {file_path, old_string, new_string, instruction}`
    - `write_file {file_path, content}`
- **Tool result:** `toolCalls[i].result = [{functionResponse:{id:<call id>,name,response:{output}|{error}}}]`. A separate `type:"user"` record with the same `functionResponse` parts follows. It links by `functionResponse.id` = `toolCalls[i].id`.
  - **Shell exit code:** `status` stays `"success"` even for a non-zero exit. The code is only in the text: `response.output = "<untrusted_context>\nOutput: …\nExit Code: 2\nProcess Group PGID: …\n</untrusted_context>"`. `resultDisplay` holds the plain output.
- **Edit diff:** `toolCalls[i].resultDisplay = {fileDiff:"Index: …\n--- a\tCurrent\n+++ b\tProposed\n@@ …",fileName,filePath,originalContent,newContent,diffStat:{…},isNewFile:false}`.
- **File write:** the same `resultDisplay` shape with `isNewFile:true` and `originalContent:""`. `args.content` holds the full text.
- **Compaction (compression):** new records are written with fresh ids:
  1. A user record with the summary. Normally this is a `<state_snapshot>`; here it is the mock's text.
  2. A gemini record "Got it. Thanks for the additional context!".
  3. Copies of the preserved recent turns.
  4. A `$patch` `removeIds` listing every pre-compression record.

  There is no explicit "compacted" flag. Detect it with `removeIds` plus the summary/"Got it" pair.
- **Interrupted turn:**
  - The cancelled tool gets a result `{functionResponse:{response:{output:"Command execution was interrupted or cancelled…",error:"Operation interrupted or cancelled."}}}`, applied through `$patch`. The toolCall `status` on disk stays `"scheduled"`.
  - On the next resume the CLI appends a gemini record `content:[{text:"[The previous response was interrupted before it completed.]"}]` with `tokens:null`.
- **When records are written:** each gemini message is written when its response completes. It is then rewritten (same id) with `toolCalls` at `scheduled`, and again at `success` or `error` with the `result`. Then the user `functionResponse` record is written. `$set lastUpdated` follows almost every write.
- **Finished or in progress:**
  - **Finished:** the last message is a `gemini` record without pending `toolCalls`.
  - **In progress:** a toolCall that is not terminal and has no `result`, or a `functionResponse` user record as the last message (the model reply is pending).
  - There is no turn-end marker.

## OpenCode (`opencode.sql`)

The fixture holds one `session` row and its `message` and `part` rows. Each row's `data` column is JSON. Ids are time-sortable (`ses_`, `msg_`, `prt_`). Order messages by `(time_created, id)` and parts by `(message_id, id)`.

Note that the 1.19.6 database also has an empty `session_message` table (the v2 layout); it is not in the dump.

- **Message `data`:**
  - User: `{role:"user",time:{created},agent,model:{providerID,modelID},summary:{diffs}}`.
  - Assistant: `{role:"assistant",parentID:<user msg id>,mode,agent,path:{cwd,root},modelID,providerID,tokens,cost,time:{created,completed?},finish?,error?,summary?}`.
  - There is one assistant message per model step: `finish:"tool-calls"` for intermediate steps and `"stop"` for the last.
- **User text:** part `{type:"text",text}`. `synthetic:true` marks text injected by the CLI.
  - With `run "msg"` and `-f`, the stored text was wrapped in literal quotes. Through the HTTP API it was not.
- **User image:** part `{type:"file",mime:"image/png",url:"data:image/png;base64,…",filename,synthetic:true}`. `run -f` also adds the synthetic text parts `Called the Read tool with the following input: {…}` and `Image read successfully`.
- **Assistant text:** part `{type:"text",text,time:{start,end}}`.
- **Reasoning:** part `{type:"reasoning",text,time:{start,end}}`.
- **Step markers:** parts `{type:"step-start"}` and `{type:"step-finish",reason:"tool-calls"|"stop",tokens,cost}`.
- **Tool call and result:** a single part `{type:"tool",tool:"bash"|"read"|"edit"|"write"|…,callID:"call_…",state:{status,input,output,metadata,title,time:{start,end}}}`. The call and its result are the same row, linked by `callID`.
  - `status` is `pending`, `running`, `completed` or `error`. An error has `state.error` (a string).
  - Shell exit code: `state.metadata.exit`. The failed command has `exit:2` and `status:"completed"`, so status alone does not mean success.
  - Inputs: `bash {command, description}`, `read {filePath}`, `edit {filePath, oldString, newString}`, `write {filePath, content}`. The `read` output is wrapped in `<path>/<type>/<content>` with `N: ` line prefixes.
- **Edit diff:** `state.metadata.diff` (a unified diff) and `state.metadata.filediff = {file,patch,additions,deletions}`.
- **File write:** `input.content` holds the full text, and `state.metadata = {filepath,exists:false,…}`, where `exists` says whether the file existed before.
- **Compaction:**
  - A user message with part `{type:"compaction",auto:false}` (`auto:true` when automatic).
  - The next assistant message has `summary:true` and `mode`/`agent` set to `"compaction"`. Its text part is the summary.
  - `session.time_compacting` is set while it runs.
- **Interrupted turn (abort):**
  - The assistant message gets `error:{name:"MessageAbortedError",data:{message:"Aborted"}}` and `time.completed`, but no `finish`.
  - The running bash part ends `status:"completed"` with output `(no output)\n\n<shell_metadata>\nUser aborted the command\n</shell_metadata>` and `metadata.exit:null`.
  - Per agentsview, other aborted tools end `status:"error"`, sometimes with `metadata.interrupted:true`.
  - If the process is killed (SIGINT on `opencode run`, seen in a trial run and not in the fixture), the message keeps no `time.completed`/`finish` and the tool part stays `status:"running"` forever.
- **When rows are written:** rows are written incrementally. The assistant message row is inserted when a step starts. Parts are inserted and updated while streaming: text `time.end` is set at the end, and tool `state` moves from pending to running to completed. `time_updated` changes on every update.
- **Finished or in progress:**
  - **Finished:** the last assistant message has `time.completed` and `finish:"stop"`, or an `error`.
  - **In progress:** it has no `time.completed`, or a tool part is `pending` or `running`.
  - A session also stays "in progress" if it was killed; treat a stale `time_updated` as abandoned.

## Uncertain or not covered

- **Gemini image input** was not recorded; the format above comes from agentsview's parser.
- **Claude `Write` over an existing file** (`type:"update"`) and **Codex file deletion** are not in the fixtures.
- **The Gemini compression** was triggered by `-p "/compress"`. The summary text is the mock's, not a real `<state_snapshot>`.
- **The fake model's replies** are minimal. Real `usage` and token numbers and Claude `signature` values are placeholders, and `requestRef` ids point to dropped `api-request` lines.
- **Formats change between versions.**
  - This Codex build writes the new `item_completed` and `world_state` records. agentsview mainly reads `response_item`, which is the stable choice.
  - This Gemini build writes `$patch` records, which agentsview does not yet fold.
