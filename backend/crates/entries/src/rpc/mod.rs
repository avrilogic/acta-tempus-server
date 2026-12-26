//! The services of this area. They translate between protobuf and the use cases
//! and decide nothing.

mod entries;
mod live;
#[cfg(test)]
pub(crate) use live::Live;
mod master_data;
mod timer;

use std::sync::Arc;

use acta_platform::App;
use acta_platform::access::{Access, Need};
use acta_platform::rpc::{millis, timestamp};
use acta_rules::permissions::Ability::{ActivitiesManage, CustomersManage, ProjectsManage};
use buffa::{EnumValue, MessageField, MessageFieldView, ProtoBox};
use buffa_types::google::protobuf::__buffa::view::TimestampView;
use buffa_types::google::protobuf::Timestamp;
use connectrpc::Router;

use crate::entry_history::ChangeKind;
use crate::pb::{
    self, ActivitiesServiceExt, CustomersServiceExt, EntriesServiceExt, LiveServiceExt, MasterDataServiceExt,
    ProjectsServiceExt, TimerServiceExt,
};

/// What each call needs; the server refuses what is not here. Where a right
/// depends on whose entry it is, the use case decides.
pub const ACCESS: &Access = &[
    ("acta.entries.v1.EntriesService/List", Need::SignedIn),
    ("acta.entries.v1.EntriesService/Summary", Need::SignedIn),
    ("acta.entries.v1.EntriesService/Create", Need::SignedIn),
    ("acta.entries.v1.EntriesService/Update", Need::SignedIn),
    ("acta.entries.v1.EntriesService/Delete", Need::SignedIn),
    ("acta.entries.v1.EntriesService/History", Need::SignedIn),
    ("acta.entries.v1.EntriesService/Revert", Need::SignedIn),
    ("acta.entries.v1.EntriesService/RevertAgentDay", Need::SignedIn),
    ("acta.entries.v1.TimerService/Get", Need::SignedIn),
    ("acta.entries.v1.TimerService/Start", Need::SignedIn),
    ("acta.entries.v1.TimerService/Pause", Need::SignedIn),
    ("acta.entries.v1.TimerService/Resume", Need::SignedIn),
    ("acta.entries.v1.TimerService/Update", Need::SignedIn),
    ("acta.entries.v1.TimerService/Stop", Need::SignedIn),
    ("acta.entries.v1.TimerService/Switch", Need::SignedIn),
    ("acta.entries.v1.TimerService/UndoSwitch", Need::SignedIn),
    ("acta.entries.v1.LiveService/Events", Need::SignedIn),
    ("acta.entries.v1.MasterDataService/List", Need::SignedIn),
    ("acta.entries.v1.MasterDataService/History", Need::SignedIn),
    ("acta.entries.v1.MasterDataService/Revert", Need::SignedIn),
    ("acta.entries.v1.ProjectsService/Get", Need::SignedIn),
    ("acta.entries.v1.ProjectsService/Create", Need::Can(ProjectsManage)),
    ("acta.entries.v1.ProjectsService/Update", Need::Can(ProjectsManage)),
    ("acta.entries.v1.ProjectsService/Delete", Need::Can(ProjectsManage)),
    ("acta.entries.v1.CustomersService/Create", Need::Can(CustomersManage)),
    ("acta.entries.v1.CustomersService/Update", Need::Can(CustomersManage)),
    ("acta.entries.v1.CustomersService/Delete", Need::Can(CustomersManage)),
    ("acta.entries.v1.ActivitiesService/Create", Need::Can(ActivitiesManage)),
    ("acta.entries.v1.ActivitiesService/Update", Need::Can(ActivitiesManage)),
    ("acta.entries.v1.ActivitiesService/Delete", Need::Can(ActivitiesManage)),
];

/// All services of the area, as each has only its own calls.
#[derive(Clone)]
struct Area(App);

/// Adds the services of this area.
pub fn register(app: &App, router: Router) -> Router {
    let area = Arc::new(Area(app.clone()));
    let router = EntriesServiceExt::register(area.clone(), router);
    let router = TimerServiceExt::register(area.clone(), router);
    let router = LiveServiceExt::register(area.clone(), router);
    let router = MasterDataServiceExt::register(area.clone(), router);
    let router = ProjectsServiceExt::register(area.clone(), router);
    let router = CustomersServiceExt::register(area.clone(), router);
    ActivitiesServiceExt::register(area, router)
}

/// An instant of a request.
fn ms(t: &MessageFieldView<TimestampView<'_>>) -> Option<i64> {
    t.as_option().map(|t| millis(t.seconds, t.nanos))
}

fn instant<P: ProtoBox<Timestamp>>(ms: impl Into<Option<i64>>) -> MessageField<Timestamp, P> {
    ms.into().map(timestamp).into()
}

/// An id of a request; empty stands for none.
fn id(id: Option<&str>) -> Option<String> {
    id.filter(|id| !id.is_empty()).map(str::to_owned)
}

/// The contract has no int64: a sum that large (68 years) ends at the last value.
fn int32(n: i64) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

fn change_kind(kind: ChangeKind) -> EnumValue<pb::ChangeKind> {
    match kind {
        ChangeKind::Created => pb::ChangeKind::CHANGE_KIND_CREATED,
        ChangeKind::Updated => pb::ChangeKind::CHANGE_KIND_UPDATED,
        ChangeKind::Deleted => pb::ChangeKind::CHANGE_KIND_DELETED,
    }
    .into()
}
