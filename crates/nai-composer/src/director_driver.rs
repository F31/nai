//! 导演请求的纯策略：按单调时钟签发候选并交给领域状态机裁决。
//!
//! 业务冷却与排队留在桥接与收件箱；导演只负责许可仲裁、保护窗口与撤权。

use nai_studio::live_director::{DirectorRequest, DirectorTask, LiveDirector, director_now};

/// Single director gate for every spoken task. Business cooldowns stay in the bridge;
/// the director owns permit arbitration, protection windows and revocation only.
pub fn director_request(
    director: &mut LiveDirector,
    sequence: &mut u64,
    task: DirectorTask,
    has_mainline: bool,
) -> Result<DirectorRequest, String> {
    let now = director_now();
    *sequence = sequence.wrapping_add(1);
    let request = DirectorRequest {
        request_id: *sequence,
        epoch: director.epoch(),
        task,
        has_mainline,
        deadline: now + director.policy().candidate_deadline,
    };
    director
        .can_grant(now, request)
        .map(|()| request)
        .map_err(|_| "BUSY".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nai_studio::live_director::{Permit, PlaybackReceipt, PlaybackState};

    fn complete(permit: Permit, samples: u64) -> PlaybackReceipt {
        PlaybackReceipt {
            permit_id: permit.id,
            epoch: permit.epoch,
            state: PlaybackState::Complete,
            played_samples: samples,
            expected_samples: samples,
        }
    }

    #[test]
    fn requests_stamp_sequence_epoch_and_refuse_while_a_permit_is_active() {
        let mut director = LiveDirector::default();
        let mut sequence = 0;
        let reply = director_request(&mut director, &mut sequence, DirectorTask::Reply, false)
            .expect("idle director grants a reply candidate");
        assert_eq!(reply.request_id, 1);
        assert_eq!(reply.epoch, director.epoch());
        assert_eq!(reply.task, DirectorTask::Reply);
        assert!(!reply.has_mainline);
        assert!(reply.deadline > director_now());

        let permit = director.commit_grant(director_now(), reply).unwrap();
        assert_eq!(
            director_request(
                &mut director,
                &mut sequence,
                DirectorTask::AutoSocial,
                false
            ),
            Err("BUSY".into())
        );
        assert_eq!(sequence, 2, "rejected requests still consume a sequence");
        assert_eq!(director.settle(complete(permit, 120)), Ok(()));

        let next = director_request(&mut director, &mut sequence, DirectorTask::Narration, true)
            .expect("idle director grants narration");
        assert_eq!(next.request_id, 3);
        assert!(next.has_mainline);
        assert_eq!(next.epoch, director.epoch());
    }
}
