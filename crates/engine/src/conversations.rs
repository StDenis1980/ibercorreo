//! Tinta: conversations, as mail programs group them: messages linked by `Message-ID` and
//! `References`, and, for mail kept without those headers, messages whose subjects are the same
//! once `Re:`, `Fwd:` and the like are taken off ([`ibercorreo_core::mail::conversations`]).

use ibercorreo_core::{Message, MessageId};

/// `messages`, newest first, as conversations: each conversation newest first, in the order of
/// its newest message. A message alone is a conversation of one.
pub fn group(messages: &[&Message]) -> Vec<Vec<MessageId>> {
    ibercorreo_core::mail::conversations(messages)
        .into_iter()
        .map(|g| g.into_iter().filter_map(|i| messages.get(i).map(|m| m.id)).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibercorreo_core::FolderId;

    #[test]
    fn replies_join_their_conversation_in_its_newest_place() {
        let msg = |id: u64, subject: &str| {
            let mut m = Message::new(MessageId(id), FolderId(0));
            m.set_subject(subject);
            m
        };
        let all = [msg(5, "Re: Budget"), msg(4, "Lunch?"), msg(3, ""), msg(2, "Budget"), msg(1, "")];
        let refs: Vec<&Message> = all.iter().collect();
        let ids = |g: &Vec<MessageId>| g.iter().map(|i| i.0).collect::<Vec<_>>();
        let groups = group(&refs);
        assert_eq!(groups.iter().map(ids).collect::<Vec<_>>(), [vec![5, 2], vec![4], vec![3], vec![1]], "no subject, no grouping");
    }
}
