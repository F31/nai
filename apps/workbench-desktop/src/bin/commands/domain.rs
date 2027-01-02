use super::*;

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub(super) enum StoryRequest {
    Status,
    SetConfig {
        config: StoryConfig,
    },
    StartTopic {
        topic: String,
    },
    ProposePrompt {
        prompt: String,
    },
    BeginVoteRound {
        closes_at_ms: u64,
    },
    CastVote {
        platform: String,
        room: String,
        uid: String,
        branch_id: String,
    },
    ResolveVote,
    RevokeBranch {
        branch_id: String,
    },
    RevokeActive,
    GenerateParagraph,
    PreparePrefetch,
    TakePrefetch {
        branch_id: String,
        version: u64,
        #[serde(default)]
        prefetch_epoch: Option<u64>,
    },
    PlayParagraph {
        branch_id: String,
        version: u64,
    },
    CommitPlayed {
        branch_id: String,
        version: u64,
        paragraph_index: usize,
        sentence_index: usize,
    },
    Fallback {
        reason: String,
        has_authorized_fallback: bool,
    },
    Rollback,
}

#[derive(serde::Serialize)]
pub(super) struct StoryResponse {
    pub(super) view: serde_json::Value,
    pub(super) outcome: Option<String>,
    pub(super) sentences: Option<Vec<String>>,
    pub(super) generator_ready: bool,
    pub(super) permit_open: bool,
}

pub(super) fn story_skill(
    request: StoryRequest,
    live: tauri::State<Live>,
) -> Result<StoryResponse, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let now = wall_clock_ms();
    let mut story = open_story_skill(data)?;
    let mut outcome = None;
    let mut sentences = None;
    match request {
        StoryRequest::Status => {}
        StoryRequest::SetConfig { config } => {
            story.set_config(config)?;
        }
        StoryRequest::StartTopic { topic } => {
            story.start_topic(&topic, now)?;
        }
        StoryRequest::ProposePrompt { prompt } => {
            story.propose_prompt(&prompt, now)?;
        }
        StoryRequest::BeginVoteRound { closes_at_ms } => {
            story.begin_vote_round(closes_at_ms, now)?;
        }
        StoryRequest::CastVote {
            platform,
            room,
            uid,
            branch_id,
        } => {
            story.cast_vote(&platform, &room, &uid, &branch_id, now)?;
        }
        StoryRequest::ResolveVote => {
            outcome = Some(match story.resolve_vote(now)? {
                VoteOutcome::Adopted { branch_id } => format!("adopted:{branch_id}"),
                VoteOutcome::Kept { reason } => format!("kept:{reason}"),
            });
        }
        StoryRequest::RevokeBranch { branch_id } => {
            story.revoke_branch(&branch_id, now)?;
        }
        StoryRequest::RevokeActive => {
            story.revoke_active(now)?;
        }
        StoryRequest::GenerateParagraph => {
            sentences = Some(story.generate_paragraph(now)?.sentences);
        }
        StoryRequest::PreparePrefetch => {
            story.prepare_prefetch()?;
        }
        StoryRequest::TakePrefetch {
            branch_id,
            version,
            prefetch_epoch,
        } => {
            if let Some(epoch) = prefetch_epoch {
                let memory = seven_domain_memory(data)?;
                if !memory.prefetch_valid(epoch) {
                    return Err("MEMORY_PREFETCH_INVALID".to_owned());
                }
            }
            sentences = story
                .take_prefetch(&branch_id, version)?
                .map(|p| p.sentences);
        }
        StoryRequest::PlayParagraph { branch_id, version } => {
            narration_available(&live)?;
            let prefetch = story
                .take_prefetch(&branch_id, version)?
                .ok_or_else(|| "STORY_STALE_BRANCH".to_owned())?;
            begin_story_live(&live, prefetch)?;
        }
        StoryRequest::CommitPlayed {
            branch_id,
            version,
            paragraph_index,
            sentence_index,
        } => {
            story.commit_played(&branch_id, version, paragraph_index, sentence_index, now)?;
        }
        StoryRequest::Fallback {
            reason,
            has_authorized_fallback,
        } => {
            outcome = Some(
                match story.fallback_on_failure(&reason, has_authorized_fallback)? {
                    FallbackDecision::UseAuthorizedFallback => "authorized_fallback".to_owned(),
                    FallbackDecision::EndGracefully => "end_gracefully".to_owned(),
                },
            );
        }
        StoryRequest::Rollback => {
            story.rollback()?;
        }
    }
    let view = serde_json::to_value(story.view()).map_err(|_| "STORY_IO")?;
    let generator_ready = active_text_model(data).is_ok_and(|config| config.is_some());
    let permit_open = live
        .live_inbox
        .lock()
        .map(|inbox| {
            let now = director_now();
            let probe = DirectorRequest {
                request_id: 0,
                epoch: inbox.director.epoch(),
                task: DirectorTask::Narration,
                has_mainline: true,
                deadline: now + std::time::Duration::from_secs(30),
            };
            inbox.director.can_grant(now, probe).is_ok()
        })
        .unwrap_or(false);
    Ok(StoryResponse {
        view,
        outcome,
        sentences,
        generator_ready,
        permit_open,
    })
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub(super) enum MemoryRequest {
    Status,
    CheckPrefetch {
        epoch: u64,
    },
    Query {
        domain: MemoryDomain,
        platform: String,
        room: String,
        uid: String,
        scope: MemoryScope,
    },
    Summary {
        scope: MemoryScope,
    },
    Remember {
        domain: MemoryDomain,
        platform: String,
        room: String,
        uid: String,
        logical_key: String,
        source: String,
        scope: MemoryScope,
        content: String,
        expires_at_ms: Option<u64>,
    },
    Correct {
        domain: MemoryDomain,
        platform: String,
        room: String,
        uid: String,
        logical_key: String,
        source: String,
        scope: MemoryScope,
        content: String,
        expires_at_ms: Option<u64>,
    },
    Forget {
        domain: MemoryDomain,
        platform: String,
        room: String,
        uid: String,
        logical_key: String,
    },
    TemporaryContext {
        platform: String,
        room: String,
        source: String,
        content: String,
        ttl_ms: u64,
    },
    PurgeExpired,
    RecordPlayedFact {
        program_id: String,
        branch_id: String,
        domain: MemoryDomain,
        platform: String,
        room: String,
        uid: String,
        source: String,
        version: u64,
        content: String,
    },
    CommitResume {
        program_id: String,
        branch_id: String,
        version: u64,
        sample_offset: u64,
        sentence_index: usize,
        playback_state: String,
        source: String,
    },
    Rollback,
}

#[derive(serde::Serialize)]
pub(super) struct MemoryResponse {
    pub(super) view: serde_json::Value,
    pub(super) prefetch_valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) matches: Option<serde_json::Value>,
}

pub(super) fn memory(
    request: MemoryRequest,
    live: tauri::State<Live>,
) -> Result<MemoryResponse, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let now = wall_clock_ms();
    let mut memory = seven_domain_memory(data)?;
    let mut prefetch_valid = true;
    let mut matches = None;
    match request {
        MemoryRequest::Status => {}
        MemoryRequest::CheckPrefetch { epoch } => {
            prefetch_valid = memory.prefetch_valid(epoch);
        }
        MemoryRequest::Query {
            domain,
            platform,
            room,
            uid,
            scope,
        } => {
            let subject = MemorySubject {
                platform,
                room,
                uid,
            };
            matches = Some(
                serde_json::to_value(memory.query(domain, &subject, scope, now))
                    .map_err(|_| "MEMORY_IO")?,
            );
        }
        MemoryRequest::Summary { scope } => {
            matches =
                Some(serde_json::to_value(memory.summary(scope, now)).map_err(|_| "MEMORY_IO")?);
        }
        MemoryRequest::Remember {
            domain,
            platform,
            room,
            uid,
            logical_key,
            source,
            scope,
            content,
            expires_at_ms,
        } => {
            memory.remember(
                seven_domain_memory::MemoryWrite {
                    domain,
                    subject: MemorySubject {
                        platform,
                        room,
                        uid,
                    },
                    logical_key,
                    source,
                    usable_scope: scope,
                    content,
                    expires_at_ms,
                },
                now,
            )?;
        }
        MemoryRequest::Correct {
            domain,
            platform,
            room,
            uid,
            logical_key,
            source,
            scope,
            content,
            expires_at_ms,
        } => {
            memory.correct(
                seven_domain_memory::MemoryWrite {
                    domain,
                    subject: MemorySubject {
                        platform,
                        room,
                        uid,
                    },
                    logical_key,
                    source,
                    usable_scope: scope,
                    content,
                    expires_at_ms,
                },
                now,
            )?;
        }
        MemoryRequest::Forget {
            domain,
            platform,
            room,
            uid,
            logical_key,
        } => {
            memory.forget(
                domain,
                &MemorySubject {
                    platform,
                    room,
                    uid,
                },
                &logical_key,
                now,
            )?;
        }
        MemoryRequest::TemporaryContext {
            platform,
            room,
            source,
            content,
            ttl_ms,
        } => {
            memory.temporary_context(&platform, &room, &source, &content, ttl_ms, now)?;
        }
        MemoryRequest::PurgeExpired => {
            memory.purge_expired(now)?;
        }
        MemoryRequest::RecordPlayedFact {
            program_id,
            branch_id,
            domain,
            platform,
            room,
            uid,
            source,
            version,
            content,
        } => {
            memory.record_played_fact(
                seven_domain_memory::PlayedFact {
                    program_id,
                    branch_id,
                    domain,
                    subject: MemorySubject {
                        platform,
                        room,
                        uid,
                    },
                    source,
                    version,
                    content,
                    at_ms: now,
                },
                now,
            )?;
        }
        MemoryRequest::CommitResume {
            program_id,
            branch_id,
            version,
            sample_offset,
            sentence_index,
            playback_state,
            source,
        } => {
            memory.commit_resume(
                seven_domain_memory::ResumeCursor {
                    program_id,
                    branch_id,
                    version,
                    sample_offset,
                    sentence_index,
                    source,
                    at_ms: now,
                },
                &playback_state,
                now,
            )?;
        }
        MemoryRequest::Rollback => {
            memory.rollback()?;
        }
    }
    Ok(MemoryResponse {
        view: serde_json::to_value(memory.view()).map_err(|_| "MEMORY_IO")?,
        prefetch_valid,
        matches,
    })
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub(super) enum CheckpointRequest {
    Status,
    Prepare {
        task_id: String,
        epoch: u64,
        expected_samples: u64,
    },
    Synthesized {
        task_id: String,
        epoch: u64,
    },
    Sample {
        task_id: String,
        epoch: u64,
        sample_offset: u64,
    },
    DeviceComplete {
        task_id: String,
        epoch: u64,
        confirmed_samples: u64,
    },
    Crash {
        task_id: String,
        point: CrashPoint,
    },
    Restart,
    ResolveUnknown {
        task_id: String,
        disposition: UnknownDisposition,
        verified_samples: Option<u64>,
    },
    Cancel {
        task_id: String,
    },
}

#[derive(serde::Serialize)]
pub(super) struct CheckpointResponse {
    pub(super) view: serde_json::Value,
    pub(super) state: Option<&'static str>,
}

pub(super) fn playback_checkpoint_command(
    request: CheckpointRequest,
    live: tauri::State<Live>,
) -> Result<CheckpointResponse, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let now = wall_clock_ms();
    let (mut checkpoint, expected) = playback_checkpoint(data)?;
    let status = matches!(request, CheckpointRequest::Status);
    let state = match request {
        CheckpointRequest::Status => None,
        CheckpointRequest::Prepare {
            task_id,
            epoch,
            expected_samples,
        } => {
            checkpoint.prepare(&task_id, epoch, expected_samples, now)?;
            Some(CheckpointState::Submitted.as_str())
        }
        CheckpointRequest::Synthesized { task_id, epoch } => {
            checkpoint.synthesized(&task_id, epoch, now)?;
            Some(CheckpointState::Submitted.as_str())
        }
        CheckpointRequest::Sample {
            task_id,
            epoch,
            sample_offset,
        } => {
            checkpoint.sample(&task_id, epoch, sample_offset, now)?;
            Some(CheckpointState::Playing.as_str())
        }
        CheckpointRequest::DeviceComplete {
            task_id,
            epoch,
            confirmed_samples,
        } => {
            checkpoint.device_complete(&task_id, epoch, confirmed_samples, now)?;
            checkpoint
                .view()
                .active
                .iter()
                .find(|record| record.task_id == task_id && record.epoch == epoch)
                .map(|record| record.state.as_str())
        }
        CheckpointRequest::Crash { task_id, point } => {
            checkpoint.crash(&task_id, point, now)?;
            checkpoint
                .view()
                .active
                .iter()
                .find(|record| record.task_id == task_id)
                .map(|record| record.state.as_str())
        }
        CheckpointRequest::Restart => {
            checkpoint.restart(now)?;
            None
        }
        CheckpointRequest::ResolveUnknown {
            task_id,
            disposition,
            verified_samples,
        } => {
            checkpoint.resolve_unknown(&task_id, disposition, verified_samples, now)?;
            checkpoint
                .view()
                .active
                .iter()
                .find(|record| record.task_id == task_id)
                .map(|record| record.state.as_str())
        }
        CheckpointRequest::Cancel { task_id } => {
            checkpoint.cancel(&task_id, now)?;
            checkpoint
                .view()
                .active
                .iter()
                .find(|record| record.task_id == task_id)
                .map(|record| record.state.as_str())
        }
    };
    if !status {
        save_playback_checkpoint(data, expected.as_ref(), &checkpoint)?;
    }
    Ok(CheckpointResponse {
        view: serde_json::to_value(checkpoint.view()).map_err(|_| "CHECKPOINT_IO")?,
        state,
    })
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub(super) enum SafetyRequest {
    Status,
    Begin {
        session_id: String,
        hard_deadline_ms: u64,
        media_lease_ms: u64,
        fault_grace_ms: u64,
        human_exception_timeout_ms: u64,
        call_cap: u64,
        on_timeout: FallbackAction,
        on_budget_exhausted: FallbackAction,
        batch_authorized: bool,
        clock_valid: bool,
        route_ready: bool,
        authorized: bool,
        content_available: bool,
        call_cap_remaining: u64,
    },
    Arm {
        clock_valid: bool,
        route_ready: bool,
        authorized: bool,
        content_available: bool,
        call_cap_remaining: u64,
    },
    Heartbeat,
    Fault {
        kind: FaultKind,
    },
    OpenException,
    Tick,
    Recover {
        epoch: u64,
        clock_valid: bool,
        route_ready: bool,
        authorized: bool,
        content_available: bool,
        call_cap_remaining: u64,
    },
    SpendCall {
        purpose: String,
        kind: SafetyCallKind,
        retry_of: Option<u64>,
    },
    FinishCall {
        call_id: u64,
        status: SafetyCallStatus,
        known_cost_micros: Option<u64>,
    },
}

#[derive(serde::Serialize)]
pub(super) struct SafetyResponse {
    pub(super) view: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) call_id: Option<u64>,
}

pub(super) fn unattended_safety(
    request: SafetyRequest,
    live: tauri::State<Live>,
) -> Result<SafetyResponse, String> {
    let data = live.data.as_ref().map_err(|error| error.clone())?;
    let now = wall_clock_ms();
    let (mut safety, expected) = open_unattended_safety(data)?;
    let status = matches!(request, SafetyRequest::Status);
    let result = (|| -> std::result::Result<Option<u64>, String> {
        Ok(match request {
            SafetyRequest::Status => None,
            SafetyRequest::Begin {
                session_id,
                hard_deadline_ms,
                media_lease_ms,
                fault_grace_ms,
                human_exception_timeout_ms,
                call_cap,
                on_timeout,
                on_budget_exhausted,
                batch_authorized,
                clock_valid,
                route_ready,
                authorized,
                content_available,
                call_cap_remaining,
            } => {
                safety
                    .begin_session(
                        &session_id,
                        SafetyPolicy {
                            media_lease_ms,
                            fault_grace_ms,
                            human_exception_timeout_ms,
                            call_cap,
                            on_timeout,
                            on_budget_exhausted,
                            batch_authorized,
                        },
                        hard_deadline_ms,
                        PreflightInput {
                            clock_valid,
                            route_ready,
                            authorized,
                            content_available,
                            call_cap_remaining,
                        },
                        now,
                    )
                    .map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::Arm {
                clock_valid,
                route_ready,
                authorized,
                content_available,
                call_cap_remaining,
            } => {
                safety
                    .arm_public_output(
                        PreflightInput {
                            clock_valid,
                            route_ready,
                            authorized,
                            content_available,
                            call_cap_remaining,
                        },
                        now,
                    )
                    .map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::Heartbeat => {
                safety.heartbeat(now).map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::Fault { kind } => {
                safety
                    .report_fault(kind, now)
                    .map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::OpenException => {
                safety
                    .open_human_exception(now)
                    .map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::Tick => {
                safety.tick(now).map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::Recover {
                epoch,
                clock_valid,
                route_ready,
                authorized,
                content_available,
                call_cap_remaining,
            } => {
                safety
                    .recover(
                        PreflightInput {
                            clock_valid,
                            route_ready,
                            authorized,
                            content_available,
                            call_cap_remaining,
                        },
                        epoch,
                        now,
                    )
                    .map_err(|code| code.to_owned())?;
                None
            }
            SafetyRequest::SpendCall {
                purpose,
                kind,
                retry_of,
            } => Some(
                safety
                    .spend_call(&purpose, kind, retry_of, now)
                    .map_err(|code| code.to_owned())?,
            ),
            SafetyRequest::FinishCall {
                call_id,
                status,
                known_cost_micros,
            } => {
                safety
                    .finish_call(call_id, status, known_cost_micros, now)
                    .map_err(|code| code.to_owned())?;
                None
            }
        })
    })();
    let call_id = if status {
        result?
    } else {
        let save = save_unattended_safety(data, expected.as_ref(), &safety);
        let call_id = result?;
        save?;
        call_id
    };
    Ok(SafetyResponse {
        view: serde_json::to_value(safety.view()).map_err(|_| "SAFETY_IO")?,
        call_id,
    })
}
