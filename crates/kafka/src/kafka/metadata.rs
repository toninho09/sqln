//! Topics and consumer groups as the metadata of the cluster describes them.

use rdkafka::error::RDKafkaErrorCode;

/// One partition of a topic, with its offsets.
#[derive(Clone)]
pub(super) struct PartitionInfo {
    pub(super) id: i32,
    pub(super) leader: i32,
    pub(super) replicas: Vec<i32>,
    pub(super) isr: Vec<i32>,
}

pub(super) struct TopicInfo {
    pub(super) name: String,
    pub(super) partitions: Vec<PartitionInfo>,
    pub(super) error: Option<String>,
}

pub(super) fn topics_of(metadata: &rdkafka::metadata::Metadata) -> Vec<TopicInfo> {
    metadata
        .topics()
        .iter()
        .map(|topic| TopicInfo {
            name: topic.name().to_owned(),
            partitions: topic
                .partitions()
                .iter()
                .map(|partition| PartitionInfo {
                    id: partition.id(),
                    leader: partition.leader(),
                    replicas: partition.replicas().to_vec(),
                    isr: partition.isr().to_vec(),
                })
                .collect(),
            error: topic
                .error()
                .map(|error| RDKafkaErrorCode::from(error).to_string()),
        })
        .collect()
}

/// Internal topics, such as `__consumer_offsets`, stay out of the explorer.
pub(super) fn is_internal(name: &str) -> bool {
    name.starts_with("__")
}

pub(super) struct Member {
    pub(super) client: String,
    pub(super) assignment: Vec<(String, i32)>,
}

pub(super) struct GroupInfo {
    pub(super) name: String,
    pub(super) state: String,
    pub(super) protocol: String,
    pub(super) members: Vec<Member>,
}

/// Reads the partitions of a member of a consumer group. The format is the one of the
/// consumer protocol: a version, then each topic with its partitions.
pub(super) fn assignment(bytes: &[u8]) -> Vec<(String, i32)> {
    fn take<'a>(bytes: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
        let (head, tail) = bytes.split_at_checked(count)?;
        *bytes = tail;
        Some(head)
    }
    fn number(bytes: &mut &[u8]) -> Option<i32> {
        take(bytes, 4).map(|four| i32::from_be_bytes([four[0], four[1], four[2], four[3]]))
    }
    let mut bytes = bytes;
    let mut found = Vec::new();
    let read = (|| {
        take(&mut bytes, 2)?;
        let topics = number(&mut bytes)?;
        for _ in 0..topics.max(0) {
            let length = take(&mut bytes, 2).map(|two| i16::from_be_bytes([two[0], two[1]]))?;
            let name = take(&mut bytes, usize::try_from(length).ok()?)?;
            let name = String::from_utf8_lossy(name).into_owned();
            for _ in 0..number(&mut bytes)?.max(0) {
                found.push((name.clone(), number(&mut bytes)?));
            }
        }
        Some(())
    })();
    let _ = read;
    found
}

pub(super) fn groups_of(list: &rdkafka::groups::GroupList) -> Vec<GroupInfo> {
    list.groups()
        .iter()
        .map(|group| GroupInfo {
            name: group.name().to_owned(),
            state: group.state().to_owned(),
            protocol: group.protocol().to_owned(),
            members: group
                .members()
                .iter()
                .map(|member| Member {
                    client: format!("{} {}", member.client_id(), member.client_host()),
                    assignment: if group.protocol_type() == "consumer" {
                        member.assignment().map(assignment).unwrap_or_default()
                    } else {
                        Vec::new()
                    },
                })
                .collect(),
        })
        .collect()
}
