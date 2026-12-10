## Context
The older workbench provides a settings sidebar and model tabs. The active voice workbench already has model forms, chat configuration, document import, and video setup.

## Goals / Non-Goals
Reuse those forms and make settings easier to locate. Video asset catalog operations are outside this layout change.

## Decisions
Open the models page on TTS by default. Mount each configuration form on first access and preserve it while switching sections in the same settings visit. Place existing video setup in Video Library and show its current scope.

## Risks / Trade-offs
Hidden forms retain unsaved changes during a settings visit. Closing settings ends that visit.
