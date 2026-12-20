use windows::{
    Win32::System::WinRT::*, UI::Notifications::Management::UserNotificationListener as Listener,
};
fn main() {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
    println!(
        "{:?}",
        Listener::Current().and_then(|l| l.GetAccessStatus())
    );
    if let Ok(l) = Listener::Current() {
        println!(
            "listener {:?}",
            l.NotificationChanged(&windows::Foundation::TypedEventHandler::new(|_, _| Ok(())))
                .and_then(|token| l.RemoveNotificationChanged(token))
        );
        println!(
            "count {:?}",
            l.GetNotificationsAsync(windows::UI::Notifications::NotificationKinds::Toast)
                .and_then(|op| op.join())
                .and_then(|list| list.Size())
        );
    }
    unsafe { RoUninitialize() }
}
