//! Event-viewer lines when the link engine applies a mapping.

use crate::domain::device::ButtonId;
use crate::domain::profile::{Action, Activator, MouseClickButton, SystemCommand};
use crate::platform::input_monitor;

pub enum LinkPhase {
    Press,
    LongPress,
}

pub fn announce(input: &Activator, action: &Action, inject_id: ButtonId, phase: LinkPhase) {
    if action.is_noop() {
        return;
    }
    if matches!(action, Action::Default)
        && crate::domain::remap::action_is_native_for(inject_id, action)
    {
        return;
    }
    let long_press = matches!(phase, LinkPhase::LongPress);
    // Device triggers fire through a stand-in proxy key: show the physical key instead.
    let (trigger, device, scope) = match input {
        Activator::Key { name } => match crate::platform::keyboards::proxy_origin(name) {
            Some((key, keyboard)) => {
                (Activator::Key { name: key }, Some(keyboard.clone()), Some(keyboard))
            }
            None => (input.clone(), None, None),
        },
        // The event viewer resolves its device from the key edge.
        Activator::OnDevice { device, input } => {
            let label = crate::platform::keyboards::label_of(device);
            ((**input).clone(), Some(label.clone()), Some(label))
        }
        Activator::Shortcut { .. } | Activator::Scroll { .. } => (input.clone(), None, None),
        Activator::Device { .. } | Activator::Mouse { .. } | Activator::RawButton { .. } => {
            let device = input_monitor::catalog_device_label();
            let scope = crate::domain::button_mapping::is_device_scoped(input)
                .then(|| device.clone())
                .flatten();
            let device = if matches!(input, Activator::Mouse { .. }) {
                None
            } else {
                device
            };
            (input.clone(), device, scope)
        }
    };
    let summary = format!(
        "link · {} → {}{}",
        input_monitor::activator_label(&trigger),
        format_action(action),
        if long_press { " (long press)" } else { "" },
    );
    input_monitor::publish_link(
        summary,
        input_monitor::LinkInfo {
            trigger: Some(trigger),
            gesture: false,
            action: action.clone(),
            long_press,
            scope,
        },
        device,
    );
}

/// A drawn gesture ran its action.
pub fn announce_gesture(action: &Action) {
    if action.is_noop() {
        return;
    }
    input_monitor::publish_link(
        format!("link · gesture → {}", format_action(action)),
        input_monitor::LinkInfo {
            trigger: None,
            gesture: true,
            action: action.clone(),
            long_press: false,
            scope: None,
        },
        None,
    );
}

pub fn format_action(action: &Action) -> String {
    match action {
        Action::Default => "기본".into(),
        Action::Disabled => "없음".into(),
        Action::MouseClick { button } => format!("클릭 {}", mouse_button_label(button)),
        Action::DoubleClick => "더블클릭".into(),
        Action::KeyStroke { keys } => {
            if keys.is_empty() {
                "키".into()
            } else {
                format!("키 {}", keys.join("+"))
            }
        }
        Action::System { command } => format!("시스템 {}", system_command_label(command)),
        Action::OpenApp { name, bundle_id } => {
            if let Some(name) = name {
                format!("앱 {name}")
            } else {
                format!("앱 {bundle_id}")
            }
        }
        Action::Scroll { dx, dy } => format!("스크롤 ({dx},{dy})"),
        Action::Macro { steps } => format!("매크로 {}단계", steps.len()),
    }
}

fn mouse_button_label(button: &MouseClickButton) -> String {
    match button {
        MouseClickButton::Left => "왼쪽".into(),
        MouseClickButton::Right => "오른쪽".into(),
        MouseClickButton::Middle => "가운데".into(),
        MouseClickButton::Back => "뒤로".into(),
        MouseClickButton::Forward => "앞으로".into(),
        MouseClickButton::Other { number } => format!("Button {}", number + 1),
    }
}

fn system_command_label(command: &SystemCommand) -> &'static str {
    match command {
        SystemCommand::MissionControl => "Mission Control",
        SystemCommand::AppExpose => "App Exposé",
        SystemCommand::ShowDesktop => "바탕화면",
        SystemCommand::Launchpad => "Launchpad",
        SystemCommand::Spotlight => "Spotlight",
        SystemCommand::AppSwitcher => "앱 전환",
        SystemCommand::CloseWindow => "창 닫기",
        SystemCommand::Save => "저장",
        SystemCommand::Cut => "잘라내기",
        SystemCommand::Copy => "복사",
        SystemCommand::Paste => "붙여넣기",
        SystemCommand::Undo => "실행 취소",
        SystemCommand::Redo => "다시 실행",
        SystemCommand::VolumeUp => "볼륨 업",
        SystemCommand::VolumeDown => "볼륨 다운",
        SystemCommand::Mute => "음소거",
        SystemCommand::PreviousTrack => "이전 트랙",
        SystemCommand::NextTrack => "다음 트랙",
        SystemCommand::PlayPause => "재생/일시정지",
        SystemCommand::MoveSpaceLeft => "Space 왼쪽",
        SystemCommand::MoveSpaceRight => "Space 오른쪽",
        SystemCommand::InputSourceNext => "입력 소스 다음",
        SystemCommand::InputSourcePrevious => "입력 소스 이전",
        SystemCommand::CenterCursor => "커서 화면 중앙",
    }
}
