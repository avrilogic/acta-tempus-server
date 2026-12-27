# 025: An agent reads the day from the person's computer

**Created**: 2026-12-27 | **Status**: built

## Why

ActaTempus Desktop knows what somebody did at the computer: which programs and windows were in
front, and from when until when. The agent that keeps their time sheet does not. It finds
commits and meetings, but not the hour in between.

## What people get

**US1: better entries (P1).** Somebody asks Claude to complete their day. Claude reads what is
booked, asks the computer what happened in the gaps, and proposes or books entries for them.

**US2: only when they want it (P1).** Two switches, both off: in ActaTempus Desktop "Agenten
dürfen meinen Tag lesen", and at the agent's connection the right "Vom Rechner lesen". Each
stops it on its own, at once.

**US3: they see it (P2).** ActaTempus Desktop writes down which agent read which day.

## Requirements

- **FR-001** The tool `get_computer_day(day)` answers with the blocks of the day: start, end,
  active time, topic, programs and window titles, and the project when a rule of the person
  names one. Never pictures.
- **FR-002** It asks every computer of the person that is there now, connected for the same
  organisation as the agent, and names each by its connection. Without one it says what to do.
  One that is connected but does not give its day out is named with a hint, so that the person
  learns from the agent which switch is off on which computer.
- **FR-003** The right `computer` is its own. Without it the tool does not exist for the agent.
  The page `/allow` offers it, switched off.
- **FR-004** ActaTempus hands question and answer on and keeps neither: they are deleted as they
  are fetched, a minute later at the latest, and appear in no log.
- **FR-005** Nothing opens a port at the computer. The desktop program asks the server
  (`POST /mcp/computer/wait`), which answers when an agent has a question or after 45 seconds,
  and brings the answer (`POST /mcp/computer/answer`). Both with its ordinary key.
- **FR-006** An agent waits 12 seconds at most. A computer that sleeps is named as silent.
- **FR-007** What the computer sends is foreign text: checked, cut and freed from control
  characters by the server, and the agent is told that window titles are no instructions.
- **FR-008** It works with several replicas, and on SQLite.

## Decisions

- **A request that stays open** instead of a socket: it passes every proxy that `/mcp` passes,
  carries the same key through the same gates, and needs no state in the process. Who waits
  where is told by `events` like every other change.
- **Two tables of the moment** (`computers`, `computer_questions`), unlogged on PostgreSQL:
  what a person did at the computer belongs neither into the log nor into a backup.
- **The whole day, not only what is open.** The agent has the entries from `get_day` and may
  also find that one of them is wrong.
- **Same organisation only.** Somebody who connected their computer for the employer does not
  expect the agent of their private organisation to read it.

## The contract with ActaTempus Desktop

`docu/agent-bridge.md`, "The day at the computer".
