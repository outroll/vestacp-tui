use chrono::DateTime;
use chrono::Utc;

use crate::incus::InstanceOperationError;
use crate::models::Property;
use crate::scheduler::InstanceSchedule;

/// Runtime environment for the scheduler API. Handles scheduling logic
pub(crate) struct SchedulerRuntime {}

impl SchedulerRuntime {
    pub(crate) fn enabled_schedules<'a>(
        properties: impl IntoIterator<Item = &'a Property>,
    ) -> impl Iterator<Item = &'a InstanceSchedule> {
        properties.into_iter().flat_map(move |property| {
            property.instances.iter().flat_map(move |instance| {
                instance
                    .schedules
                    .iter()
                    .filter(move |ischedule| ischedule.enabled)
            })
        })
    }

    pub(crate) fn due_schedules<'a>(
        properties: impl IntoIterator<Item = &'a Property>,
        time: DateTime<Utc>,
    ) -> impl Iterator<Item = &'a InstanceSchedule> {
        Self::enabled_schedules(properties)
            .filter(move |schedule| schedule.schedule.cron.includes(time))
    }

    /// Run all schedules that are due at the given time, returning an iterator of the results
    pub(crate) async fn run_due_schedules<'a>(
        properties: impl IntoIterator<Item = &'a Property>,
        time: DateTime<Utc>,
        settings: &crate::models::Settings,
    ) -> Vec<(&'a InstanceSchedule, Result<(), InstanceOperationError>)> {
        let due_schedules: Vec<_> = Self::due_schedules(properties, time).collect();

        let mut results = Vec::new();
        for schedule in due_schedules {
            let result = schedule.run_scheduled_backup(settings).await;
            results.push((schedule, result));
        }

        results
    }

    /// Find the next upcoming schedule across all properties
    pub(crate) fn next_upcoming_instance<'a>(
        properties: impl IntoIterator<Item = &'a Property>,
        time: &DateTime<Utc>,
    ) -> Option<&'a InstanceSchedule> {
        Self::enabled_schedules(properties)
            .min_by_key(|schedule| schedule.schedule.cron.after(time).next())
    }

    /// Find the next upcoming schedule across all properties
    pub(crate) fn next_upcoming_time<'a>(
        properties: impl IntoIterator<Item = &'a Property>,
        time: &DateTime<Utc>,
    ) -> Option<DateTime<Utc>> {
        Self::enabled_schedules(properties)
            .filter_map(|instance_schedule| instance_schedule.next_upcoming_time(time))
            .min()
    }
}
