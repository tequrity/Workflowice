# Statistics

## What this page is

An overview of your work for a day, week, month, 90 days or a custom period. The period is counted from the day selected in the calendar on the right. The switch above the cards: <kbd>My work</kbd> — only your tasks from the chat and events; <kbd>Agents</kbd> — AI agents' work in Flow channels, separately.

## How to pick a period or a day

1. Top right — <kbd>Day</kbd> · <kbd>Week</kbd> · <kbd>Month</kbd> · <kbd>90 days</kbd> · <kbd>Custom</kbd>. A week runs Monday to Sunday, a month is a calendar month.
2. Pick any day in the calendar on the right — the statistics show the day, week or month it belongs to.
3. The ‹ › arrows next to the period label go to the previous and next period.
4. <kbd>Custom</kbd> — set the dates in the "from … to …" fields (`01/11/2026` or with the calendar button in the field), or click the start day in the calendar and then the end day with <kbd>Shift</kbd>. The period is highlighted in the calendar.

## How to read a single day

1. Choose <kbd>Day</kbd> and a day in the calendar.
2. "Tasks of the day" is an hour scale: one row per task, bars show when it ran, the sum is on the right. ✓ — the task is finished. Hover a bar to see its time.
3. The "First and last task" card shows when the working day started and ended.
4. The <kbd>Agents</kbd> tab shows the same scale per Flow channel.

![A single day](../../img/stats-day.png)

## How to read the time chart

1. Bars — working time per day: time when at least one task was running.
2. The line in the second accent colour — the 7-day median, counted over the days you worked only (days off don't drag it to zero). Its latest value sits at its end.
3. Hover a day (or reach it with <kbd>Tab</kbd>) — the tooltip shows working time, the median and total task time for that day. Task time exceeds working time when tasks ran in parallel: each task counts in full.
4. Below — "Activity per day": chat entries, tasks started and finished; hover a day for its numbers.

## How to read agent statistics

1. Press <kbd>Agents</kbd> above the cards — the choice is remembered.
2. Cards: total agent time, on how many days they worked, commits and spend for the period (an estimate by the prices in <kbd>Settings → Flow</kbd>).
3. The chart — agents' active time per day; hover a day to see which channels worked.
4. The table — each channel: time, days, commits, spend.

## If something went wrong

- **The time chart is empty.** No time was tracked in the period — start a timer ▶ under a chat entry.
- **A dash in the "Spend" column.** The channel is closed (its spend log is gone) or the agent is not Claude Code.
- **A "*" next to the cost or "≥" before the total.** "*" — several channels are open in one folder and share Claude Code's spend log (the folder counts once in the total). "≥" — not everything is in the total: some channels are closed or a model has no price in <kbd>Settings → Flow</kbd>; hover the card to see what.
- **The day scale is empty.** No time was tracked that day — pick another day in the calendar or press ‹.
