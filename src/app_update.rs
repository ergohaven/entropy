const ENTROPY_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/ergohaven/entropy/releases/latest";
const ENTROPY_LATEST_RELEASE_PAGE: &str = "https://github.com/ergohaven/entropy/releases/latest";
const RMK_RELEASES_API: &str = "https://api.github.com/repos/ergohaven/rmk/releases";
const QMK_RELEASES_API: &str = "https://api.github.com/repos/ergohaven/vial-qmk/releases";
const ERGOHAVEN_VENDOR_ID: u16 = 0xE126;

pub(crate) fn current_build_commit() -> Option<&'static str> {
    option_env!("ENTROPY_BUILD_COMMIT")
}

pub(crate) fn current_build_label() -> String {
    match current_build_commit() {
        Some(commit) => format!("{} ({})", env!("ENTROPY_PUBLIC_VERSION"), &commit[..8]),
        None => env!("ENTROPY_PUBLIC_VERSION").to_owned(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UpdateAsset {
    pub(crate) name: String,
    pub(crate) url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VersionRelation {
    UpdateAvailable,
    UpToDate,
    DevelopmentBuild,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UpdateAssetState {
    Available(UpdateAsset),
    MissingForPlatform,
    MetadataUnavailable,
}

#[derive(Clone, Debug)]
pub(crate) struct UpdateCheckResult {
    pub(crate) latest_version: String,
    pub(crate) release_url: String,
    pub(crate) asset: UpdateAssetState,
    pub(crate) relation: VersionRelation,
}

impl UpdateCheckResult {
    pub(crate) fn downloadable_asset(&self) -> Option<&UpdateAsset> {
        match &self.asset {
            UpdateAssetState::Available(asset) => Some(asset),
            UpdateAssetState::MissingForPlatform | UpdateAssetState::MetadataUnavailable => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FirmwareReleaseFamily {
    Rmk,
    Rynk,
    QmkMigration,
    Qmk,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FirmwareReleaseTarget {
    pub(crate) family: FirmwareReleaseFamily,
    pub(crate) current_version: String,
    pub(crate) asset_prefix: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FirmwareUpdateCheckResult {
    pub(crate) latest_version: String,
    pub(crate) release_url: String,
    pub(crate) asset: UpdateAsset,
    pub(crate) relation: VersionRelation,
    pub(crate) qmk_release_order: Option<std::sync::Arc<QmkReleaseOrder>>,
}

type FirmwareReleaseDate = chrono::DateTime<chrono::FixedOffset>;
type FirmwarePublication = (semver::Version, Option<FirmwareReleaseDate>);

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct QmkReleaseOrder {
    tag: String,
    published_at: FirmwareReleaseDate,
    history: Vec<FirmwarePublication>,
}

impl QmkReleaseOrder {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn permits_update(&self, installed: &semver::Version, proposed_tag: &str) -> bool {
        self.tag == proposed_tag
            && parse_firmware_version(proposed_tag).is_some_and(|version| &version != installed)
            && latest_publication(&self.history, installed)
                .is_some_and(|published| published < self.published_at)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum UpdateCheckOutcome {
    Success(UpdateCheckResult),
    Failed(String),
}

#[derive(Clone, Debug)]
pub(crate) enum FirmwareUpdateCheckOutcome {
    Success(FirmwareUpdateCheckResult),
    Unavailable,
    Failed(String),
}

#[derive(Debug)]
pub(crate) enum UpdateCheckState {
    Idle,
    Checking {
        #[cfg(not(target_arch = "wasm32"))]
        receiver: std::sync::mpsc::Receiver<UpdateCheckOutcome>,
    },
    Ready(UpdateCheckResult),
    Failed(String),
}

impl Default for UpdateCheckState {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Debug)]
pub(crate) enum FirmwareUpdateCheckState {
    Unsupported,
    Checking {
        target: FirmwareReleaseTarget,
        #[cfg(not(target_arch = "wasm32"))]
        receiver: std::sync::mpsc::Receiver<FirmwareUpdateCheckOutcome>,
    },
    Ready {
        target: FirmwareReleaseTarget,
        result: FirmwareUpdateCheckResult,
    },
    Unavailable {
        target: FirmwareReleaseTarget,
    },
    Failed {
        target: FirmwareReleaseTarget,
        error: String,
    },
}

impl Default for FirmwareUpdateCheckState {
    fn default() -> Self {
        Self::Unsupported
    }
}

#[derive(serde::Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(serde::Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

enum EntropyReleaseAssets {
    Known(Vec<GitHubAsset>),
    Unavailable,
}

struct LatestEntropyRelease {
    tag_name: String,
    html_url: String,
    assets: EntropyReleaseAssets,
}

pub(crate) fn current_platform_label() -> String {
    format!("{} {}", normalized_os_label(), normalized_arch_label())
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct ReleaseCheck {
    cached: Option<(std::time::Instant, UpdateCheckOutcome)>,
    waiters: Vec<std::sync::mpsc::Sender<UpdateCheckOutcome>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ReleaseCheck {
    fn subscribe(&mut self) -> (UpdateCheckState, bool) {
        // Share both in-flight work and recent official-release results across repeated checks.
        if let Some((at, outcome)) = &self.cached {
            if at.elapsed() < std::time::Duration::from_secs(60) {
                return (
                    match outcome {
                        UpdateCheckOutcome::Success(result) => {
                            UpdateCheckState::Ready(result.clone())
                        }
                        UpdateCheckOutcome::Failed(error) => {
                            UpdateCheckState::Failed(error.clone())
                        }
                    },
                    false,
                );
            }
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let start = self.waiters.is_empty();
        self.waiters.push(sender);
        (UpdateCheckState::Checking { receiver }, start)
    }

    fn complete(&mut self, outcome: UpdateCheckOutcome) {
        self.cached = Some((std::time::Instant::now(), outcome.clone()));
        for sender in self.waiters.drain(..) {
            let _ = sender.send(outcome.clone());
        }
    }
}

/// Firmware update checking remains independent of the app's package channel.
pub(crate) fn app_updates_managed_by_flatpak() -> bool {
    #[cfg(target_os = "linux")]
    {
        crate::linux_setup::flatpak_app_id().is_some()
    }
    #[cfg(not(target_os = "linux"))]
    false
}

pub(crate) fn start_update_check() -> UpdateCheckState {
    if app_updates_managed_by_flatpak() {
        return UpdateCheckState::Idle;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static CHECK: std::sync::OnceLock<std::sync::Mutex<ReleaseCheck>> =
            std::sync::OnceLock::new();
        let check = CHECK.get_or_init(Default::default);
        let (state, start) = check.lock().unwrap().subscribe();
        if start {
            std::thread::spawn(move || {
                let result = fetch_latest_release().map(|release| {
                    let mut result = build_update_result(release);
                    // A local build can contain an official release even when its
                    // package version has not yet been bumped.
                    if option_env!("ENTROPY_BUILD_DEVELOPMENT") == Some("true") {
                        if let Some(commit) = current_build_commit() {
                            result.relation = stable_source_relation(
                                result.relation,
                                compare_source_commits(commit, &result.latest_version).ok(),
                            );
                        }
                    }
                    result
                });
                let outcome = match result {
                    Ok(result) => UpdateCheckOutcome::Success(result),
                    Err(error) => UpdateCheckOutcome::Failed(error),
                };
                check.lock().unwrap().complete(outcome);
            });
        }
        state
    }

    #[cfg(target_arch = "wasm32")]
    {
        UpdateCheckState::Failed("Update checks are not available in the web build".to_owned())
    }
}

pub(crate) fn start_firmware_update_check(
    target: Option<FirmwareReleaseTarget>,
) -> FirmwareUpdateCheckState {
    let Some(target) = target else {
        return FirmwareUpdateCheckState::Unsupported;
    };

    #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
    {
        if let Some(result) = rmk_actions_test_result(&target) {
            return FirmwareUpdateCheckState::Ready { target, result };
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let worker_target = target.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let outcome = match fetch_firmware_releases(match worker_target.family {
                FirmwareReleaseFamily::Rmk | FirmwareReleaseFamily::Rynk => RMK_RELEASES_API,
                FirmwareReleaseFamily::Qmk | FirmwareReleaseFamily::QmkMigration => {
                    QMK_RELEASES_API
                }
            }) {
                Ok(releases) => build_firmware_update_result(&worker_target, releases)
                    .map(FirmwareUpdateCheckOutcome::Success)
                    .unwrap_or(FirmwareUpdateCheckOutcome::Unavailable),
                Err(error) => FirmwareUpdateCheckOutcome::Failed(error),
            };
            let _ = sender.send(outcome);
        });
        FirmwareUpdateCheckState::Checking { target, receiver }
    }

    #[cfg(target_arch = "wasm32")]
    {
        FirmwareUpdateCheckState::Failed {
            target,
            error: "Update checks are not available in the web build".to_owned(),
        }
    }
}

#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
fn rmk_actions_test_result(target: &FirmwareReleaseTarget) -> Option<FirmwareUpdateCheckResult> {
    use crate::firmware_flash::actions_test as test;

    if target.family != FirmwareReleaseFamily::Rynk
        || !crate::firmware_flash::compatible_version(&target.current_version)
    {
        return None;
    }
    let artifact = test::artifact_for(&target.asset_prefix)?;
    build_firmware_update_result(
        target,
        vec![GitHubRelease {
            tag_name: test::VERSION.to_owned(),
            html_url: test::RUN_URL.to_owned(),
            draft: false,
            prerelease: false,
            published_at: None,
            assets: vec![GitHubAsset {
                name: artifact.release_name(),
                browser_download_url: test::RUN_URL.to_owned(),
            }],
        }],
    )
}

#[cfg(all(test, debug_assertions, not(target_arch = "wasm32")))]
#[test]
#[ignore = "requires the downloaded RMK #79 test archives"]
fn firmware_flash_pr275_revision_three_artifacts() {
    use crate::firmware_flash::{actions_test, profiles::PROFILES};

    for profile in PROFILES {
        let prefix = profile.archive;
        let target = rynk_firmware_release_target(
            0xe126,
            profile.product_id,
            Some("0.3"),
            &serde_json::json!({"entropy": {"firmwareUpdate": {"asset": prefix}}}),
            profile.has_dongle(),
        )
        .unwrap_or_else(|| panic!("missing release target for {prefix}"));
        assert_eq!(target.family, FirmwareReleaseFamily::Rynk, "{prefix}");
        assert_eq!(target.asset_prefix, prefix);
        let FirmwareUpdateCheckState::Ready { result, .. } =
            start_firmware_update_check(Some(target))
        else {
            panic!("missing pinned {prefix} ZIP in ENTROPY_PR275_RYNK3_DIR");
        };
        assert_eq!(
            result.relation,
            VersionRelation::UpdateAvailable,
            "{prefix}"
        );
        assert_eq!(result.latest_version, actions_test::VERSION, "{prefix}");
        let images = actions_test::load_images(
            *profile,
            &result.latest_version,
            &result.asset.name,
            &result.asset.url,
        )
        .unwrap()
        .unwrap_or_else(|error| panic!("{prefix}: {error:#}"));
        assert_eq!(
            images.iter().map(|(part, _)| *part).collect::<Vec<_>>(),
            profile.parts,
            "{prefix}"
        );
        for other in PROFILES
            .iter()
            .filter(|other| other.product_id == profile.product_id && other.archive != prefix)
        {
            let error = actions_test::load_images(
                *other,
                &result.latest_version,
                &result.asset.name,
                &result.asset.url,
            )
            .unwrap()
            .unwrap_err();
            assert_eq!(
                error.to_string(),
                "Actions artifact does not match this keyboard"
            );
        }
    }
}

pub(crate) fn ensure_firmware_update_check(
    state: &mut FirmwareUpdateCheckState,
    target: Option<FirmwareReleaseTarget>,
) {
    if firmware_update_target(state) == target.as_ref() {
        return;
    }
    *state = start_firmware_update_check(target);
}

pub(crate) fn poll_update_check(state: &mut UpdateCheckState) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let outcome = match state {
            UpdateCheckState::Checking { receiver } => match receiver.try_recv() {
                Ok(outcome) => Some(outcome),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    *state = UpdateCheckState::Failed("Update check thread died".to_owned());
                    return;
                }
            },
            _ => None,
        };

        if let Some(outcome) = outcome {
            *state = match outcome {
                UpdateCheckOutcome::Success(result) => UpdateCheckState::Ready(result),
                UpdateCheckOutcome::Failed(error) => UpdateCheckState::Failed(error),
            };
        }
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = state;
    }
}

pub(crate) fn poll_firmware_update_check(state: &mut FirmwareUpdateCheckState) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let outcome = match state {
            FirmwareUpdateCheckState::Checking { receiver, .. } => match receiver.try_recv() {
                Ok(outcome) => Some(outcome),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    let target = firmware_update_target(state)
                        .expect("checking state always has a target")
                        .clone();
                    *state = FirmwareUpdateCheckState::Failed {
                        target,
                        error: "Update check thread died".to_owned(),
                    };
                    return;
                }
            },
            _ => None,
        };

        if let Some(outcome) = outcome {
            let target = firmware_update_target(state)
                .expect("checking state always has a target")
                .clone();
            *state = match outcome {
                FirmwareUpdateCheckOutcome::Success(result) => {
                    FirmwareUpdateCheckState::Ready { target, result }
                }
                FirmwareUpdateCheckOutcome::Unavailable => {
                    FirmwareUpdateCheckState::Unavailable { target }
                }
                FirmwareUpdateCheckOutcome::Failed(error) => {
                    FirmwareUpdateCheckState::Failed { target, error }
                }
            };
        }
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = state;
    }
}

pub(crate) fn update_available(state: &UpdateCheckState) -> bool {
    matches!(
        state,
        UpdateCheckState::Ready(UpdateCheckResult {
            relation: VersionRelation::UpdateAvailable,
            ..
        })
    )
}

pub(crate) fn firmware_update_available(state: &FirmwareUpdateCheckState) -> bool {
    matches!(
        state,
        FirmwareUpdateCheckState::Ready {
            result: FirmwareUpdateCheckResult {
                relation: VersionRelation::UpdateAvailable,
                ..
            },
            ..
        }
    )
}

pub(crate) fn firmware_update_check_pending(state: &FirmwareUpdateCheckState) -> bool {
    matches!(state, FirmwareUpdateCheckState::Checking { .. })
}

pub(crate) fn firmware_update_target(
    state: &FirmwareUpdateCheckState,
) -> Option<&FirmwareReleaseTarget> {
    match state {
        FirmwareUpdateCheckState::Unsupported => None,
        FirmwareUpdateCheckState::Checking { target, .. }
        | FirmwareUpdateCheckState::Ready { target, .. }
        | FirmwareUpdateCheckState::Unavailable { target }
        | FirmwareUpdateCheckState::Failed { target, .. } => Some(target),
    }
}

pub(crate) fn rmk_firmware_release_target(
    vendor_id: u16,
    product_id: u16,
    firmware_version: Option<&str>,
    vial_json: &serde_json::Value,
    legacy_qube: bool,
    native_rmk_marker: bool,
) -> Option<FirmwareReleaseTarget> {
    if vendor_id != ERGOHAVEN_VENDOR_ID || phenom_qmk_asset_prefix(product_id).is_some() {
        return None;
    }

    let current_version = firmware_version?.trim();
    if current_version.is_empty() {
        return None;
    }

    let explicit_asset = vial_json
        .pointer("/entropy/firmwareUpdate/asset")
        .and_then(serde_json::Value::as_str)
        .and_then(normalized_asset_prefix);
    let explicit_metadata_present = vial_json.pointer("/entropy/firmwareUpdate/asset").is_some();
    let firmware_name_is_rmk = vial_json
        .pointer("/firmware/name")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|name| name.to_ascii_lowercase().contains("rmk"));
    let legacy_zero_major = numeric_version_parts(current_version).first() == Some(&0);
    let catalog_asset = rmk_asset_prefix(product_id, legacy_qube);

    if explicit_metadata_present && explicit_asset.is_none() {
        return None;
    }
    if explicit_asset.is_none() && !(firmware_name_is_rmk || native_rmk_marker || legacy_zero_major)
    {
        return None;
    }

    Some(FirmwareReleaseTarget {
        family: FirmwareReleaseFamily::Rmk,
        current_version: current_version.to_owned(),
        asset_prefix: explicit_asset.or_else(|| catalog_asset.map(str::to_owned))?,
    })
}

/// Keep the protocol separate from the model: RMK 0.3.0 made Rynk the
/// unsuffixed package and moved Vial firmware to explicit `-vial` archives.
pub(crate) fn rynk_firmware_release_target(
    vendor_id: u16,
    product_id: u16,
    firmware_version: Option<&str>,
    board_definition: &serde_json::Value,
    legacy_qube: bool,
) -> Option<FirmwareReleaseTarget> {
    if vendor_id == ERGOHAVEN_VENDOR_ID {
        if let Some(asset) = match product_id {
            0x0052 => Some("phenom"),
            0x0053 => Some("phenom-mini"),
            0x0054 => Some("phenom-micro"),
            _ => None,
        } {
            if let Some(declared) = board_definition.pointer("/entropy/firmwareUpdate/asset") {
                if normalized_asset_prefix(declared.as_str()?)? != asset {
                    return None;
                }
            }
            let version = firmware_version?.trim();
            parse_firmware_version(version)?;
            return Some(FirmwareReleaseTarget {
                family: FirmwareReleaseFamily::Rynk,
                current_version: version.to_owned(),
                asset_prefix: asset.to_owned(),
            });
        }
    }
    let mut target = rmk_firmware_release_target(
        vendor_id, product_id, firmware_version, board_definition, legacy_qube, true,
    )?;
    // The classic splits use the same USB IDs and model UID with and without
    // Qube. Native builds include an explicit archive selector in both cases.
    if let (Some(standalone), Some(qube)) = (
        rmk_asset_prefix(product_id, false),
        rmk_asset_prefix(product_id, true),
    ) {
        if standalone != qube
            && (board_definition.pointer("/entropy/firmwareUpdate/asset").is_none()
                || (target.asset_prefix != standalone && target.asset_prefix != qube))
        {
            return None;
        }
    }
    target.family = FirmwareReleaseFamily::Rynk;
    Some(target)
}

#[cfg(test)]
pub(crate) fn firmware_release_target(
    vendor_id: u16,
    product_id: u16,
    firmware_version: Option<&str>,
    vial_json: &serde_json::Value,
    legacy_qube: bool,
    native_rmk_marker: bool,
) -> Option<FirmwareReleaseTarget> {
    firmware_release_target_for_usb(
        vendor_id, product_id, firmware_version, vial_json, legacy_qube, native_rmk_marker, None,
    )
}

pub(crate) fn firmware_release_target_for_usb(
    vendor_id: u16,
    product_id: u16,
    firmware_version: Option<&str>,
    vial_json: &serde_json::Value,
    legacy_qube: bool,
    native_rmk_marker: bool,
    usb_product: Option<&str>,
) -> Option<FirmwareReleaseTarget> {
    let version = firmware_version?.trim();
    let firmware_name_is_rmk = vial_json
        .pointer("/firmware/name")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|name| name.to_ascii_lowercase().contains("rmk"));
    let explicit_family = match vial_json.pointer("/entropy/firmwareUpdate/family") {
        None => None,
        Some(value) => Some(match value.as_str()? {
            "rmk" => FirmwareReleaseFamily::Rmk,
            "qmk" => FirmwareReleaseFamily::Qmk,
            _ => return None,
        }),
    };
    let is_rmk = native_rmk_marker
        || numeric_version_parts(version).first() == Some(&0)
        || firmware_name_is_rmk
        || explicit_family == Some(FirmwareReleaseFamily::Rmk);
    if explicit_family == Some(FirmwareReleaseFamily::Qmk) && is_rmk {
        return None;
    }
    // Phenom's Vial session offers either a QMK update or a manual
    // migration from older RMK/Vial. Native RMK has its own release target.
    if vendor_id == ERGOHAVEN_VENDOR_ID {
        if let Some(asset) = phenom_qmk_asset_prefix(product_id) {
            parse_firmware_version(version)?;
            return Some(FirmwareReleaseTarget {
                family: if is_rmk {
                    FirmwareReleaseFamily::QmkMigration
                } else {
                    FirmwareReleaseFamily::Qmk
                },
                current_version: version.to_owned(),
                asset_prefix: asset.to_owned(),
            });
        }
    }
    // Asset-only overrides predate QMK checks and belong to RMK. QMK revision
    // overrides declare family = "qmk" alongside the asset to avoid changing that contract.
    let family = explicit_family.unwrap_or_else(|| {
        if is_rmk || vial_json.pointer("/entropy/firmwareUpdate/asset").is_some() {
            FirmwareReleaseFamily::Rmk
        } else {
            FirmwareReleaseFamily::Qmk
        }
    });
    if family == FirmwareReleaseFamily::Rmk {
        return rmk_firmware_release_target(
            vendor_id,
            product_id,
            Some(version),
            vial_json,
            legacy_qube,
            native_rmk_marker || explicit_family == Some(FirmwareReleaseFamily::Rmk),
        );
    }
    if vendor_id != ERGOHAVEN_VENDOR_ID {
        return None;
    }
    parse_firmware_version(version)?;
    let reported_variant = qmk_shared_pid_asset(product_id, usb_product, vial_json);
    let explicit = vial_json.pointer("/entropy/firmwareUpdate/asset");
    let asset_prefix = if let Some(value) = explicit {
        let asset = normalized_asset_prefix(value.as_str()?)?;
        if reported_variant.is_some_and(|reported| reported != asset) {
            return None;
        }
        asset
    } else {
        let mut variants = QMK_RELEASE_PROFILES.iter().filter(|(pid, _, _)| *pid == product_id);
        let (_, asset, _) = variants.next()?;
        if variants.next().is_none() {
            (*asset).to_owned()
        } else {
            reported_variant?.to_owned()
        }
    };
    Some(FirmwareReleaseTarget {
        family: FirmwareReleaseFamily::Qmk,
        current_version: version.to_owned(),
        asset_prefix,
    })
}

/// Match exact product descriptors from the QMK release definitions. Trackball
/// shares its product string between sensor revisions, which publish distinct
/// DPI choices in the Vial definition instead.
fn qmk_shared_pid_asset(
    product_id: u16,
    usb_product: Option<&str>,
    definition: &serde_json::Value,
) -> Option<&'static str> {
    if product_id == 0x0090 && usb_product == Some("Trackball") {
        const TRACKBALL_V1: &[&str] = &[
            "DPI", "400", "500", "630", "800", "1000", "1250", "1600", "2000",
            "2500", "3200", "4000", "5000", "6300", "8000", "8200 (max)",
        ];
        const TRACKBALL_V2: &[&str] = &[
            "DPI", "100", "200", "300", "400", "500", "600", "800", "1000",
            "1200", "1600", "2000", "2500", "3200", "4000", "5000",
        ];
        let mut dpi = definition.pointer("/layouts/labels")?.as_array()?.iter()
            .filter_map(serde_json::Value::as_array)
            .filter(|values| values.first().and_then(serde_json::Value::as_str) == Some("DPI"));
        let choices = dpi.next()?;
        if dpi.next().is_some() {
            return None;
        }
        return [(TRACKBALL_V1, "trackball_v1"), (TRACKBALL_V2, "trackball_v2")].into_iter()
            .find_map(|(published, asset)| {
                choices.iter().map(serde_json::Value::as_str)
                    .eq(published.iter().copied().map(Some)).then_some(asset)
            });
    }
    Some(match (product_id, usb_product?) {
        (0x0051, "HPD v2") => "hpd_v2",
        (0x0051, "HPD v2 ball/enc") => "hpd_v2_ball_enc",
        (0x0051, "HPD v2 enc/ball") => "hpd_v2_enc_ball",
        (0x0051, "HPD v2 enc/enc") => "hpd_v2_enc_enc",
        (0x0051, "HPD v2 enc/joy") => "hpd_v2_enc_joy",
        (0x0051, "HPD v2 enc/touch") => "hpd_v2_enc_touch",
        (0x0051, "HPD v2 touch/enc") => "hpd_v2_touch_enc",
        (0x0061, "Velvet v2") => "velvet_v2",
        (0x0061, "Velvet v3") => "velvet_v3",
        (0x0070, "K:03 v1/v2") => "k03_v1_v2",
        (0x0070, "K:03 v3/v4") => "k03_v3_v4",
        (0x0080, "Imperial44 v1/v2") => "imperial44_v1_v2",
        (0x0080, "Imperial44 v3/v4") => "imperial44_v3_v4",
        (0x00a1, "K:03 PRO v1 65mm") => "k03pro_65mm_v1",
        (0x00a1, "K:03 PRO v2/v3") => "k03pro_v2_v3",
        _ => return None,
    })
}

/// Published RP2040 builds from the Vial-QMK release matrix.
pub(crate) const QMK_RELEASE_PROFILES: &[(u16, &str, bool)] = &[
    (0x0010, "remnant_v1", true),
    (0x0020, "k02_v1", true),
    (0x0030, "planeta_v1", false),
    (0x0031, "planeta_v2", false),
    (0x0040, "macropad_v1", false),
    (0x0041, "macropad_v2", false),
    (0x0042, "macropad_v3", false),
    (0x0050, "hpd_v1", true),
    (0x0051, "hpd_v2", true),
    (0x0051, "hpd_v2_ball_enc", true),
    (0x0051, "hpd_v2_enc_ball", true),
    (0x0051, "hpd_v2_enc_enc", true),
    (0x0051, "hpd_v2_enc_joy", true),
    (0x0051, "hpd_v2_enc_touch", true),
    (0x0051, "hpd_v2_touch_enc", true),
    (0x0052, "phenom_v1", true),
    (0x0053, "phenom_mini_v1", true),
    (0x0054, "phenom_micro_v1", true),
    (0x0060, "velvet_v1", true),
    (0x0061, "velvet_v2", true),
    (0x0061, "velvet_v3", true),
    (0x0070, "k03_v1_v2", true),
    (0x0070, "k03_v3_v4", true),
    (0x0080, "imperial44_v1_v2", true),
    (0x0080, "imperial44_v3_v4", true),
    (0x0090, "trackball_v1", false),
    (0x0090, "trackball_v2", false),
    (0x00a0, "k03pro_43mm_v1", true),
    (0x00a1, "k03pro_65mm_v1", true),
    (0x00a1, "k03pro_v2_v3", true),
    (0x00b0, "sm30_v1", false),
    (0x00b2, "sm62_v1", true),
];

fn phenom_qmk_asset_prefix(product_id: u16) -> Option<&'static str> {
    match product_id {
        0x0052 => Some("phenom_v1"),
        0x0053 => Some("phenom_mini_v1"),
        0x0054 => Some("phenom_micro_v1"),
        _ => None,
    }
}

fn rmk_asset_prefix(product_id: u16, qube: bool) -> Option<&'static str> {
    match (product_id, qube) {
        (0x0036, false) => Some("op36"),
        (0x0036, true) => Some("op36-qube"),
        (0x0044, false) => Some("imperial44"),
        (0x0044, true) => Some("imperial44-qube"),
        (0x0070, false) => Some("k03"),
        (0x0070, true) => Some("k03-qube"),
        (0x00BE, false) => Some("velvet"),
        (0x00BE, true) => Some("velvet-qube"),
        (0x0074, _) => Some("k04"),
        (0x0075, _) => Some("k04-mini"),
        (0x0076, _) => Some("k04-micro"),
        (0x0071, _) => Some("k04-qube"),
        (0x0072, _) => Some("k04-mini-qube"),
        (0x0073, _) => Some("k04-micro-qube"),
        _ => None,
    }
}

fn normalized_asset_prefix(value: &str) -> Option<String> {
    let value = value.trim().to_ascii_lowercase();
    let valid = !value.is_empty()
        && value.len() <= 64
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-._".contains(&byte)
        })
        && value
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && value
            .as_bytes()
            .last()
            .is_some_and(u8::is_ascii_alphanumeric)
        && !value.contains("..");
    valid.then_some(value)
}

pub(crate) fn open_url_in_browser(url: &str) -> bool {
    open_trusted_release_url(url, launch_url_in_browser)
}

fn open_trusted_release_url(url: &str, launch: impl FnOnce(&str) -> bool) -> bool {
    if !is_trusted_release_url(url) {
        log::warn!("Refusing to open an untrusted update URL");
        return false;
    }

    launch(url)
}

fn launch_url_in_browser(url: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let url = url
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                std::ptr::null(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        return result as usize > 32;
    }
    #[cfg(target_os = "macos")]
    {
        return std::process::Command::new("open")
            .arg(url)
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
    }
    #[cfg(target_os = "linux")]
    {
        return std::process::Command::new("xdg-open")
            .arg(url)
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = url;
        false
    }
}

fn is_trusted_release_url(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    if !is_trusted_github_release_url(&url) {
        return false;
    }

    let Some(segments) = url.path_segments() else {
        return false;
    };
    match segments.collect::<Vec<_>>().as_slice() {
        ["ergohaven", repository @ ("entropy" | "rmk" | "vial-qmk"), "releases", "tag", tag] => {
            !repository.is_empty() && !tag.is_empty()
        }
        ["ergohaven", repository @ ("entropy" | "rmk" | "vial-qmk"), "releases", "download", tag, asset] => {
            !repository.is_empty() && !tag.is_empty() && !asset.is_empty()
        }
        _ => false,
    }
}

fn is_trusted_github_release_url(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("github.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch_latest_release() -> Result<LatestEntropyRelease, String> {
    fetch_latest_release_with_fallback(
        || fetch_github_json(ENTROPY_LATEST_RELEASE_API).and_then(latest_entropy_release_from_api),
        fetch_latest_release_from_redirect,
    )
}

fn fetch_latest_release_with_fallback(
    fetch_from_api: impl FnOnce() -> Result<LatestEntropyRelease, String>,
    fetch_from_redirect: impl FnOnce() -> Result<LatestEntropyRelease, String>,
) -> Result<LatestEntropyRelease, String> {
    match fetch_from_api() {
        Ok(release) => Ok(release),
        Err(api_error) => fetch_from_redirect().map_err(|redirect_error| {
            format!("{api_error}; GitHub Releases fallback failed: {redirect_error}")
        }),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch_latest_release_from_redirect() -> Result<LatestEntropyRelease, String> {
    let response = ureq::get(ENTROPY_LATEST_RELEASE_PAGE)
        .set("User-Agent", concat!("Entropy/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|error| format!("GitHub Releases request failed: {error}"))?;

    release_from_latest_release_redirect(response.get_url())
}

fn latest_entropy_release_from_api(release: GitHubRelease) -> Result<LatestEntropyRelease, String> {
    if parse_canonical_entropy_release_tag(&release.tag_name).is_none() {
        return Err("GitHub API did not return a canonical stable Entropy version".to_owned());
    }
    let url_tag = parse_entropy_release_url(&release.html_url)
        .map_err(|error| format!("GitHub API release URL was invalid: {error}"))?;
    if url_tag != release.tag_name {
        return Err("GitHub API release tag and URL did not match".to_owned());
    }

    Ok(LatestEntropyRelease {
        html_url: canonical_entropy_release_url(&release.tag_name),
        tag_name: release.tag_name,
        assets: EntropyReleaseAssets::Known(release.assets),
    })
}

fn release_from_latest_release_redirect(url: &str) -> Result<LatestEntropyRelease, String> {
    let tag_name = parse_entropy_release_url(url)?;

    Ok(LatestEntropyRelease {
        html_url: canonical_entropy_release_url(&tag_name),
        tag_name,
        assets: EntropyReleaseAssets::Unavailable,
    })
}

fn parse_entropy_release_url(url: &str) -> Result<String, String> {
    let parsed = url::Url::parse(url)
        .map_err(|error| format!("GitHub Releases redirect URL was invalid: {error}"))?;

    if !is_trusted_github_release_url(&parsed) {
        return Err("GitHub Releases redirect URL was not trusted".to_owned());
    }

    let Some(segments) = parsed.path_segments() else {
        return Err("GitHub Releases redirect URL had no path".to_owned());
    };
    let segments = segments.collect::<Vec<_>>();
    let ["ergohaven", "entropy", "releases", "tag", tag] = segments.as_slice() else {
        return Err("GitHub Releases redirect URL was not an Entropy release tag".to_owned());
    };
    if parse_canonical_entropy_release_tag(tag).is_none() {
        return Err(
            "GitHub Releases redirect URL did not contain a canonical Entropy version".to_owned(),
        );
    }

    Ok((*tag).to_owned())
}

fn parse_canonical_entropy_release_tag(tag: &str) -> Option<semver::Version> {
    let label = tag.strip_prefix('v')?;
    let version = parse_semver(label)?;
    let canonical = if label.split('.').count() == 2 {
        format!("v{}.{}", version.major, version.minor)
    } else {
        format!("v{version}")
    };
    if !version.pre.is_empty() || !version.build.is_empty() || canonical != tag {
        return None;
    }
    Some(version)
}

fn canonical_entropy_release_url(tag: &str) -> String {
    format!("https://github.com/ergohaven/entropy/releases/tag/{tag}")
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch_github_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T, String> {
    ureq::get(url)
        .timeout(std::time::Duration::from_secs(15))
        .set("User-Agent", concat!("Entropy/", env!("CARGO_PKG_VERSION")))
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| format!("GitHub request failed: {error}"))?
        .into_json::<T>()
        .map_err(|error| format!("GitHub response parse failed: {error}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch_firmware_releases(api: &str) -> Result<Vec<GitHubRelease>, String> {
    // Include the installed historical release even after it leaves the first
    // page: release chronology, not a larger legacy version, orders a reset series.
    let mut releases = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for page in 1.. {
        let batch: Vec<GitHubRelease> =
            fetch_github_json(&format!("{api}?per_page=100&page={page}"))?;
        let complete = batch.len() < 100;
        for release in batch {
            if !seen.insert(release.html_url.clone()) {
                return Err("GitHub returned duplicate firmware release pages".to_owned());
            }
            releases.push(release);
        }
        if complete {
            return Ok(releases);
        }
    }
    unreachable!()
}

fn build_update_result(latest: LatestEntropyRelease) -> UpdateCheckResult {
    let LatestEntropyRelease {
        tag_name,
        html_url,
        assets,
    } = latest;
    let asset = match assets {
        EntropyReleaseAssets::Known(assets) => assets
            .into_iter()
            .find(platform_asset_matches)
            .map(|asset| {
                UpdateAssetState::Available(UpdateAsset {
                    name: asset.name,
                    url: asset.browser_download_url,
                })
            })
            .unwrap_or(UpdateAssetState::MissingForPlatform),
        EntropyReleaseAssets::Unavailable => UpdateAssetState::MetadataUnavailable,
    };
    let relation = compare_local_build_to_release(
        env!("CARGO_PKG_VERSION"),
        &tag_name,
        option_env!("ENTROPY_BUILD_DEVELOPMENT") == Some("true"),
    );

    UpdateCheckResult {
        latest_version: tag_name,
        release_url: html_url,
        asset,
        relation,
    }
}

fn build_firmware_update_result(
    target: &FirmwareReleaseTarget,
    releases: Vec<GitHubRelease>,
) -> Option<FirmwareUpdateCheckResult> {
    let qmk = target.family == FirmwareReleaseFamily::Qmk;
    let current = parse_firmware_version(&target.current_version);
    let publications = releases
        .iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let date = firmware_release_date(release);
            // An undated QMK alias makes the installed version's place in
            // history unknown. Keep the existing RMK date handling.
            (qmk || date.is_some()).then_some((parse_firmware_version(&release.tag_name)?, date))
        })
        .collect::<Vec<_>>();
    let installed_date = current.as_ref().and_then(|version| latest_publication(&publications, version));
    let candidates = releases
        .into_iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|mut release| {
            let version = parse_firmware_version(&release.tag_name)?;
            if !version.pre.is_empty() || !version.build.is_empty() {
                return None;
            }
            let expected_asset = match target.family {
                FirmwareReleaseFamily::Rynk => {
                    let variant = if version >= semver::Version::new(0, 3, 0) {
                        ""
                    } else {
                        "-rynk"
                    };
                    format!("{}{variant}-{}.zip", target.asset_prefix, release.tag_name)
                }
                FirmwareReleaseFamily::Rmk => {
                    // Preserve manual Vial downloads without sending a Vial board
                    // to the new native default archive. No Vial flashing is offered.
                    let native_default = version >= semver::Version::new(0, 3, 0);
                    let variant = if native_default { "-vial" } else { "" };
                    format!("{}{variant}-{}.zip", target.asset_prefix, release.tag_name)
                }
                FirmwareReleaseFamily::Qmk | FirmwareReleaseFamily::QmkMigration => {
                    format!("{}_{}.uf2", release.tag_name, target.asset_prefix)
                }
            };
            let asset = release
                .assets
                .drain(..)
                .find(|asset| asset.name == expected_asset)?;
            Some(((firmware_release_date(&release), version), release, asset))
        })
        .collect::<Vec<_>>();
    let ((published_at, version), release, asset) =
        candidates.iter().max_by(|left, right| left.0.cmp(&right.0))?;
    // Keep the existing deterministic manual download candidate, but don't
    // use the version number to authorize flashing across a numbering reset.
    let ambiguous_qmk_candidates = qmk && candidates.iter().any(|((date, other), _, _)| {
        other != version && (date.is_none() || date == published_at)
    });
    let relation = if target.family == FirmwareReleaseFamily::QmkMigration {
        // Installed RMK and target QMK versions belong to independent series.
        VersionRelation::UpdateAvailable
    } else if ambiguous_qmk_candidates {
        VersionRelation::Unknown
    } else if current.as_ref() == Some(version) {
        VersionRelation::UpToDate
    } else if let (Some(installed), Some(latest)) =
        (installed_date, *published_at)
    {
        match installed.cmp(&latest) {
            std::cmp::Ordering::Less => VersionRelation::UpdateAvailable,
            std::cmp::Ordering::Equal => VersionRelation::Unknown,
            std::cmp::Ordering::Greater => VersionRelation::DevelopmentBuild,
        }
    } else if qmk {
        VersionRelation::Unknown
    } else {
        compare_firmware_versions(&target.current_version, &release.tag_name)
    };

    Some(FirmwareUpdateCheckResult {
        qmk_release_order: if qmk && !ambiguous_qmk_candidates {
            published_at.map(|published_at| std::sync::Arc::new(QmkReleaseOrder {
                tag: release.tag_name.clone(),
                published_at,
                history: publications,
            }))
        } else {
            None
        },
        latest_version: release.tag_name.clone(),
        release_url: release.html_url.clone(),
        asset: UpdateAsset {
            name: asset.name.clone(),
            url: asset.browser_download_url.clone(),
        },
        relation,
    })
}

fn latest_publication(
    publications: &[FirmwarePublication],
    version: &semver::Version,
) -> Option<FirmwareReleaseDate> {
    let mut latest = None;
    for (candidate, date) in publications {
        if candidate == version {
            latest = latest.max(Some((*date)?));
        }
    }
    latest
}

#[cfg(test)]
pub(super) fn qmk_release_result_for_test(
    target: &FirmwareReleaseTarget,
    tags: &[(&str, &str)],
    assetless_tag: Option<&str>,
) -> FirmwareUpdateCheckResult {
    let releases = tags.iter().map(|(tag, published_at)| {
        let name = format!("{tag}_{}.uf2", target.asset_prefix);
        GitHubRelease {
            tag_name: (*tag).into(),
            html_url: format!("https://github.com/ergohaven/vial-qmk/releases/tag/{tag}"),
            draft: false,
            prerelease: false,
            published_at: Some((*published_at).into()),
            assets: if assetless_tag == Some(*tag) {
                Vec::new()
            } else {
                vec![GitHubAsset {
                    browser_download_url: format!(
                        "https://github.com/ergohaven/vial-qmk/releases/download/{tag}/{name}"
                    ),
                    name,
                }]
            },
        }
    }).collect();
    build_firmware_update_result(target, releases).expect("QMK test release")
}

fn platform_asset_matches(asset: &GitHubAsset) -> bool {
    asset_matches_platform(std::env::consts::OS, std::env::consts::ARCH, &asset.name)
}

fn asset_matches_platform(os: &str, arch: &str, name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    match (os, arch) {
        ("linux", "x86_64") => name.ends_with(".appimage") && name.contains("x86_64"),
        ("linux", "aarch64") => {
            name.ends_with("-linux-arm64.zip")
                || (name.ends_with(".appimage") && name.contains("aarch64"))
        }
        ("windows", "x86_64") => {
            name.ends_with(".exe") && name.contains("windows") && name.contains("x86_64")
        }
        ("macos", "aarch64") => {
            name.ends_with("-macos-universal.dmg")
                || (name.ends_with(".dmg") && name.contains("macos") && name.contains("arm64"))
        }
        ("macos", "x86_64") => {
            name.ends_with("-macos-universal.dmg")
                || (name.ends_with(".dmg") && name.contains("macos") && name.contains("x86_64"))
        }
        _ => false,
    }
}

fn compare_entropy_versions(current: &str, latest: &str) -> VersionRelation {
    let ordering = match (parse_semver(current), parse_semver(latest)) {
        (Some(current), Some(latest)) => current.cmp_precedence(&latest),
        _ => numeric_version_parts(current).cmp(&numeric_version_parts(latest)),
    };
    match ordering {
        std::cmp::Ordering::Less => VersionRelation::UpdateAvailable,
        std::cmp::Ordering::Equal => VersionRelation::UpToDate,
        std::cmp::Ordering::Greater => VersionRelation::DevelopmentBuild,
    }
}

fn compare_local_build_to_release(
    current: &str,
    latest: &str,
    development: bool,
) -> VersionRelation {
    if development {
        if let (Some(current), Some(latest)) = (parse_semver(current), parse_semver(latest)) {
            if (current.major, current.minor, current.patch)
                >= (latest.major, latest.minor, latest.patch)
            {
                return VersionRelation::DevelopmentBuild;
            }
        }
    }
    compare_entropy_versions(current, latest)
}

#[cfg(not(target_arch = "wasm32"))]
fn compare_source_commits(current: &str, latest: &str) -> Result<VersionRelation, String> {
    if current == latest {
        return Ok(VersionRelation::UpToDate);
    }
    #[derive(serde::Deserialize)]
    struct Comparison {
        status: String,
    }
    // Both references come from the pinned upstream API or build metadata.
    let comparison: Comparison = fetch_github_json(&format!(
        "https://api.github.com/repos/ergohaven/entropy/compare/{current}...{latest}"
    ))?;
    source_relation(&comparison.status).ok_or_else(|| "Unknown GitHub comparison status".to_owned())
}

fn source_relation(status: &str) -> Option<VersionRelation> {
    match status {
        "ahead" => Some(VersionRelation::UpdateAvailable),
        "identical" => Some(VersionRelation::UpToDate),
        "behind" => Some(VersionRelation::DevelopmentBuild),
        "diverged" => Some(VersionRelation::Unknown),
        _ => None,
    }
}

fn stable_source_relation(
    version: VersionRelation,
    source: Option<VersionRelation>,
) -> VersionRelation {
    match source {
        // Divergent branches have no ancestry ordering. The selected Stable
        // track still offers a release with a higher major/minor/patch version.
        Some(VersionRelation::Unknown) => version,
        Some(relation) => relation,
        // Never notify about a possible cross-branch upgrade without evidence.
        None if version == VersionRelation::UpdateAvailable => VersionRelation::Unknown,
        None => version,
    }
}

fn firmware_release_date(release: &GitHubRelease) -> Option<FirmwareReleaseDate> {
    chrono::DateTime::parse_from_rfc3339(release.published_at.as_deref()?).ok()
}

pub(crate) fn parse_firmware_version(version: &str) -> Option<semver::Version> {
    let version = version.trim().strip_prefix('v').unwrap_or(version.trim());
    // Normalization is internal only; retain the exact tag/label for display and assets.
    if version.split('.').count() == 2 {
        semver::Version::parse(&format!("{version}.0")).ok()
    } else {
        semver::Version::parse(version).ok()
    }
}

pub(crate) fn format_firmware_version(major: u32, minor: u32, patch: u32) -> String {
    if patch == 0 {
        format!("{major}.{minor}")
    } else {
        format!("{major}.{minor}.{patch}")
    }
}

pub(crate) fn firmware_version_label(
    runtime: Option<&str>,
    definition: Option<&str>,
) -> Option<String> {
    match (runtime, definition) {
        (Some(runtime), Some(label))
            if parse_firmware_version(runtime).is_some()
                && parse_firmware_version(runtime) == parse_firmware_version(label) =>
        {
            Some(label.to_owned())
        }
        (Some(runtime), _) => Some(runtime.to_owned()),
        (None, definition) => definition.map(str::to_owned),
    }
}

fn compare_firmware_versions(current: &str, latest: &str) -> VersionRelation {
    let (Some(current), Some(latest)) = (
        parse_firmware_version(current),
        parse_firmware_version(latest),
    ) else {
        return VersionRelation::Unknown;
    };
    match current.cmp_precedence(&latest) {
        std::cmp::Ordering::Less => VersionRelation::UpdateAvailable,
        std::cmp::Ordering::Equal => VersionRelation::UpToDate,
        std::cmp::Ordering::Greater => VersionRelation::DevelopmentBuild,
    }
}

fn parse_semver(version: &str) -> Option<semver::Version> {
    let version = version.trim();
    let version = version.strip_prefix('v').unwrap_or(version);
    // Two-component release labels compare as SemVer, without changing their
    // displayed tag or historical three-component labels.
    if version.split('.').count() == 2 {
        return semver::Version::parse(&format!("{version}.0")).ok();
    }
    semver::Version::parse(version).ok()
}

fn numeric_version_parts(version: &str) -> Vec<u64> {
    version
        .trim()
        .trim_start_matches('v')
        .split(|ch: char| !ch.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .take(3)
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

fn normalized_os_label() -> &'static str {
    match std::env::consts::OS {
        "linux" => "Linux",
        "windows" => "Windows",
        "macos" => "macOS",
        other => other,
    }
}

fn normalized_arch_label() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x86_64",
        "aarch64" => "arm64",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn firmware_flash_registry_agrees_with_release_discovery() {
        // Phenom profiles are exercised by the opt-in archive matrix. Official
        // discovery for those models is covered by the QMK migration test.
        for profile in crate::firmware_flash::profiles::PROFILES
            .iter()
            .filter(|profile| phenom_qmk_asset_prefix(profile.product_id).is_none())
        {
            let release = super::rynk_firmware_release_target(
                0xe126,
                profile.product_id,
                Some("0.3.0"),
                &serde_json::json!({"entropy": {"firmwareUpdate": {"asset": profile.archive}}}),
                profile.has_dongle(),
            )
            .unwrap();
            assert_eq!(release.asset_prefix, profile.archive);
        }
    }

    use super::*;

    fn entropy_release(tag: &str, assets: &[&str]) -> GitHubRelease {
        GitHubRelease {
            tag_name: tag.to_owned(),
            html_url: format!("https://github.com/ergohaven/entropy/releases/tag/{tag}"),
            draft: false,
            prerelease: false,
            published_at: None,
            assets: assets
                .iter()
                .map(|name| GitHubAsset {
                    name: (*name).to_owned(),
                    browser_download_url: format!(
                        "https://github.com/ergohaven/entropy/releases/download/{tag}/{name}"
                    ),
                })
                .collect(),
        }
    }

    fn current_platform_asset_name() -> Option<&'static str> {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("linux", "x86_64") => Some("entropy-v0.3.21-x86_64.AppImage"),
            ("linux", "aarch64") => Some("entropy-v0.3.21-aarch64.AppImage"),
            ("windows", "x86_64") => Some("Entropy-Windows-v0.3.21-x86_64.exe"),
            ("macos", "aarch64") => Some("Entropy-macOS-v0.3.21-arm64.dmg"),
            ("macos", "x86_64") => Some("Entropy-macOS-v0.3.21-x86_64.dmg"),
            _ => None,
        }
    }

    fn release(tag: &str, draft: bool, prerelease: bool, assets: &[&str]) -> GitHubRelease {
        GitHubRelease {
            tag_name: tag.to_owned(),
            html_url: format!("https://github.com/ergohaven/rmk/releases/tag/{tag}"),
            draft,
            prerelease,
            published_at: None,
            assets: assets
                .iter()
                .map(|name| GitHubAsset {
                    name: (*name).to_owned(),
                    browser_download_url: format!(
                        "https://github.com/ergohaven/rmk/releases/download/{tag}/{name}"
                    ),
                })
                .collect(),
        }
    }

    #[test]
    fn builds_tag_only_release_from_latest_redirect() {
        let release = release_from_latest_release_redirect(
            "https://github.com/ergohaven/entropy/releases/tag/v0.3.21",
        )
        .unwrap();

        assert_eq!(release.tag_name, "v0.3.21");
        assert_eq!(
            release.html_url,
            "https://github.com/ergohaven/entropy/releases/tag/v0.3.21"
        );
        assert!(matches!(release.assets, EntropyReleaseAssets::Unavailable));
    }

    #[test]
    fn rejects_noncanonical_or_untrusted_latest_redirects() {
        for url in [
            "https://github.com/ergohaven/another-repo/releases/tag/v0.3.21",
            "https://github.com/ergohaven/entropy/releases/tag/release%2Fv0.3.21",
            "https://github.com/ergohaven/entropy/releases/tag/v0%2E3%2E21",
            "https://github.com/ergohaven/entropy/releases/tag/v0.3.21-rc.1",
            "https://github.com/ergohaven/entropy/releases/tag/v0.3.21+build.1",
            "https://github.com/ergohaven/entropy/releases/tag/v0.03.21",
            "https://github.com/ergohaven/entropy/releases/tag/v0",
            "https://github.com/ergohaven/entropy/releases/tag/0.3.21",
            "https://github.com/ergohaven/entropy/releases/tag/v0.3.21?source=update",
            "https://github.com/ergohaven/entropy/releases/tag/",
        ] {
            assert!(release_from_latest_release_redirect(url).is_err(), "{url}");
        }
    }

    #[test]
    fn uses_api_release_with_complete_asset_metadata() {
        let mut fallback_requested = false;
        let latest = fetch_latest_release_with_fallback(
            || {
                latest_entropy_release_from_api(entropy_release(
                    "v0.3.21",
                    &["entropy-v0.3.21-x86_64.AppImage"],
                ))
            },
            || {
                fallback_requested = true;
                Err("fallback should not be requested".to_owned())
            },
        )
        .unwrap();

        assert_eq!(latest.tag_name, "v0.3.21");
        assert!(matches!(latest.assets, EntropyReleaseAssets::Known(_)));
        assert!(!fallback_requested);
    }

    #[test]
    fn rejects_api_release_when_tag_and_url_do_not_match() {
        let mut release = entropy_release("v0.3.21", &[]);
        release.html_url = "https://github.com/ergohaven/entropy/releases/tag/v0.3.20".to_owned();

        assert!(latest_entropy_release_from_api(release).is_err());
    }

    #[test]
    fn rejects_noncanonical_api_release_tags() {
        for tag in ["0.3.21", "v0.3.21-rc.1", "v0.3.21+build.1", "v0.03.21"] {
            assert!(latest_entropy_release_from_api(entropy_release(tag, &[])).is_err());
        }
    }

    #[test]
    fn linux_arm64_finds_the_bundle_without_matching_it_on_other_platforms() {
        let bundle = "entropy-v0.8-linux-arm64.zip";
        assert!(asset_matches_platform("linux", "aarch64", bundle));
        assert!(asset_matches_platform(
            "linux", "aarch64", "entropy-v0.7-aarch64.AppImage"
        ));
        for (os, arch) in [("linux", "x86_64"), ("macos", "aarch64"), ("windows", "x86_64")] {
            assert!(!asset_matches_platform(os, arch, bundle));
        }
    }

    #[test]
    fn both_macs_accept_the_universal_dmg_without_accepting_the_other_legacy_architecture() {
        for (arch, other) in [("aarch64", "x86_64"), ("x86_64", "arm64")] {
            assert!(asset_matches_platform(
                "macos", arch, "entropy-v0.8-macos-universal.dmg"
            ));
            assert!(!asset_matches_platform(
                "macos", arch, &format!("entropy-v0.7-macos-{other}.dmg")
            ));
            assert!(!asset_matches_platform(
                "macos", arch, "entropy-v0.8-macos-universal.app.zip"
            ));
        }
        assert!(!asset_matches_platform(
            "linux", "x86_64", "entropy-v0.8-macos-universal.dmg"
        ));
    }

    #[test]
    fn each_platform_selects_only_its_own_asset_from_the_public_inventory() {
        // Mirrors scripts/prepare_release_assets.py SUFFIXES.
        let inventory = [
            "entropy-v0.8-x86_64.AppImage",
            "entropy-v0.8-amd64.deb",
            "entropy-v0.8-x86_64.rpm",
            "entropy-v0.8-x86_64.pkg.tar.zst",
            "entropy-v0.8-aarch64.AppImage",
            "entropy-v0.8-arm64.deb",
            "entropy-v0.8-aarch64.rpm",
            "entropy-v0.8-aarch64.pkg.tar.zst",
            "entropy-v0.8-windows-x86_64.exe",
            "entropy-v0.8-macos-arm64.dmg",
            "entropy-v0.8-macos-x86_64.dmg",
        ];
        for (os, arch, expected) in [
            ("linux", "x86_64", Some("entropy-v0.8-x86_64.AppImage")),
            ("linux", "aarch64", Some("entropy-v0.8-aarch64.AppImage")),
            ("windows", "x86_64", Some("entropy-v0.8-windows-x86_64.exe")),
            ("macos", "aarch64", Some("entropy-v0.8-macos-arm64.dmg")),
            ("macos", "x86_64", Some("entropy-v0.8-macos-x86_64.dmg")),
            ("windows", "aarch64", None),
            ("linux", "riscv64", None),
        ] {
            let matches: Vec<_> = inventory
                .iter()
                .copied()
                .filter(|name| asset_matches_platform(os, arch, name))
                .collect();
            assert_eq!(
                matches,
                expected.into_iter().collect::<Vec<_>>(),
                "{os}/{arch}"
            );
        }
    }

    #[test]
    fn complete_api_metadata_distinguishes_available_and_missing_assets() {
        let Some(asset_name) = current_platform_asset_name() else {
            return;
        };
        let available = build_update_result(
            latest_entropy_release_from_api(entropy_release("v0.3.21", &[asset_name])).unwrap(),
        );
        let missing = build_update_result(
            latest_entropy_release_from_api(entropy_release("v0.3.21", &[])).unwrap(),
        );

        assert!(matches!(
            &available.asset,
            UpdateAssetState::Available(UpdateAsset { name, .. }) if name == asset_name
        ));
        assert_eq!(
            available
                .downloadable_asset()
                .map(|asset| asset.name.as_str()),
            Some(asset_name)
        );
        assert_eq!(missing.asset, UpdateAssetState::MissingForPlatform);
        assert!(missing.downloadable_asset().is_none());
    }

    #[test]
    fn uses_tag_only_redirect_after_api_failure() {
        let latest = fetch_latest_release_with_fallback(
            || Err("GitHub request failed: rate limited".to_owned()),
            || {
                release_from_latest_release_redirect(
                    "https://github.com/ergohaven/entropy/releases/tag/v999.0.0",
                )
            },
        )
        .unwrap();
        let result = build_update_result(latest);

        assert_eq!(result.latest_version, "v999.0.0");
        assert_eq!(
            result.release_url,
            "https://github.com/ergohaven/entropy/releases/tag/v999.0.0"
        );
        assert_eq!(result.asset, UpdateAssetState::MetadataUnavailable);
        assert!(result.downloadable_asset().is_none());
        assert_eq!(result.relation, VersionRelation::UpdateAvailable);
    }

    #[test]
    fn reports_api_and_redirect_failures_together() {
        let result = fetch_latest_release_with_fallback(
            || Err("GitHub request failed: rate limited".to_owned()),
            || Err("GitHub Releases request failed: unavailable".to_owned()),
        );
        let Err(error) = result else {
            panic!("fallback should have failed");
        };

        assert_eq!(
            error,
            "GitHub request failed: rate limited; GitHub Releases fallback failed: GitHub Releases request failed: unavailable"
        );
    }

    #[test]
    fn compares_prerelease_versions_using_semver_precedence() {
        assert_eq!(
            compare_entropy_versions("0.3.21-rc.1", "v0.3.21"),
            VersionRelation::UpdateAvailable
        );
        assert_eq!(
            compare_entropy_versions("0.3.21", "v0.3.21-rc.1"),
            VersionRelation::DevelopmentBuild
        );
        assert_eq!(
            compare_entropy_versions("0.3.21", "v0.3.21"),
            VersionRelation::UpToDate
        );
        assert_eq!(
            compare_entropy_versions("0.3.21+local", "v0.3.21"),
            VersionRelation::UpToDate
        );
    }

    #[test]
    fn public_release_labels_match_internal_semver_and_development_identity() {
        assert_eq!(
            parse_entropy_release_url("https://github.com/ergohaven/entropy/releases/tag/v0.7")
                .unwrap(),
            "v0.7"
        );
        assert_eq!(
            parse_canonical_entropy_release_tag("v0.7"),
            Some(semver::Version::new(0, 7, 0))
        );
        assert_eq!(
            compare_local_build_to_release("0.7.0", "v0.7", false),
            VersionRelation::UpToDate
        );
        assert_eq!(
            compare_local_build_to_release("0.7.0", "v0.7", true),
            VersionRelation::DevelopmentBuild
        );
        assert_eq!(
            compare_entropy_versions("0.6.0", "v0.7"),
            VersionRelation::UpdateAvailable
        );
    }

    #[test]
    fn local_checkout_does_not_offer_the_same_version_stable_release() {
        assert_eq!(
            compare_local_build_to_release("0.5.0-test.4", "v0.5.0", true),
            VersionRelation::DevelopmentBuild
        );
        assert_eq!(
            compare_local_build_to_release("0.5.0-test.4", "v0.6.0", true),
            VersionRelation::UpdateAvailable
        );
        assert_eq!(
            compare_local_build_to_release("0.5.0-rc.1", "v0.5.0", false),
            VersionRelation::UpdateAvailable
        );
    }

    #[test]
    fn commit_ancestry_decides_updates_without_downgrading_a_local_build() {
        assert_eq!(
            source_relation("ahead"),
            Some(VersionRelation::UpdateAvailable)
        );
        assert_eq!(
            source_relation("identical"),
            Some(VersionRelation::UpToDate)
        );
        assert_eq!(
            source_relation("behind"),
            Some(VersionRelation::DevelopmentBuild)
        );
        assert_eq!(source_relation("diverged"), Some(VersionRelation::Unknown));
        assert_eq!(source_relation("unknown"), None);
    }

    #[test]
    fn stable_track_preserves_ancestry_proof_and_reports_unavailable_comparisons() {
        let future = compare_local_build_to_release("0.5.0-test.4", "v0.6.0", true);
        assert_eq!(
            stable_source_relation(future, None),
            VersionRelation::Unknown
        );
        assert_eq!(
            stable_source_relation(future, source_relation("diverged")),
            VersionRelation::UpdateAvailable
        );
        assert_eq!(
            stable_source_relation(future, source_relation("behind")),
            VersionRelation::DevelopmentBuild
        );
        let same = compare_local_build_to_release("0.5.0-test.4", "v0.5.0", true);
        assert_eq!(
            stable_source_relation(same, None),
            VersionRelation::DevelopmentBuild
        );
        assert_eq!(
            stable_source_relation(same, source_relation("ahead")),
            VersionRelation::UpdateAvailable
        );
    }

    #[test]
    fn repeated_checks_share_work_and_cache_both_success_and_failure() {
        let mut track = ReleaseCheck::default();
        let (mut first, start) = track.subscribe();
        assert!(start);
        let (mut second, start) = track.subscribe();
        assert!(!start);
        track.complete(UpdateCheckOutcome::Failed("rate limited".into()));
        poll_update_check(&mut first);
        poll_update_check(&mut second);
        assert!(matches!(first, UpdateCheckState::Failed(_)));
        assert!(matches!(second, UpdateCheckState::Failed(_)));
        let (cached, start) = track.subscribe();
        assert!(!start);
        assert!(matches!(cached, UpdateCheckState::Failed(_)));
        track.cached.as_mut().unwrap().0 -= std::time::Duration::from_secs(61);
        assert!(track.subscribe().1, "expired results can be refreshed");
        let result = build_update_result(
            latest_entropy_release_from_api(entropy_release("v0.5.0", &[])).unwrap(),
        );
        track.complete(UpdateCheckOutcome::Success(result));
        assert!(matches!(
            track.subscribe(),
            (UpdateCheckState::Ready(_), false)
        ));
    }

    #[test]
    fn old_channel_preference_is_ignored_when_loading_settings() {
        let mut legacy = serde_json::to_value(super::super::AppSettings::default()).unwrap();
        legacy["development_updates"] = true.into();
        legacy["app_update_notifications"] = true.into();
        let settings: super::super::AppSettings = serde_json::from_value(legacy).unwrap();
        assert!(settings.app_update_notifications);
        assert!(serde_json::to_value(settings)
            .unwrap()
            .get("development_updates")
            .is_none());
    }

    #[test]
    fn actions_artifacts_are_not_release_downloads() {
        for url in [
            "https://github.com/ergohaven/entropy/actions/runs/123",
            "https://github.com/ergohaven/entropy/actions/runs/123/artifacts/456",
        ] {
            assert!(!is_trusted_release_url(url), "{url}");
        }
    }

    #[test]
    fn trusts_entropy_and_rmk_release_urls() {
        for url in [
            "https://github.com/ergohaven/entropy/releases/tag/v0.3.0",
            "https://github.com/ergohaven/entropy/releases/download/v0.3.0/Entropy-Windows-x86_64.exe",
            "https://github.com/ergohaven/entropy/releases/tag/release%2Fv0.3.0",
            "https://github.com/ergohaven/rmk/releases/tag/v0.1.6",
            "https://github.com/ergohaven/rmk/releases/download/v0.1.6/k04-v0.1.6.zip",
        ] {
            assert!(is_trusted_release_url(url), "{url}");
        }
    }

    #[test]
    fn rejects_untrusted_update_urls() {
        for url in [
            "http://github.com/ergohaven/entropy/releases/tag/v0.3.0",
            "https://github.com.evil.invalid/ergohaven/entropy/releases/tag/v0.3.0",
            "https://github.com/ergohaven/another-repo/releases/tag/v0.3.0",
            "https://github.com/attacker/rmk/releases/tag/v0.1.6",
            "https://github.com/ergohaven/entropy/issues",
            "file:///C:/Windows/System32/calc.exe",
            "https://github.com/ergohaven/entropy/releases/tag/",
            "https://github.com/ergohaven/entropy/releases/download/",
            "https://github.com/ergohaven/entropy/releases/tag/v0.3.0/extra",
            "https://github.com/ergohaven/entropy/releases/download/v0.3.0/nested/Entropy.exe",
            "https://github.com/ergohaven/entropy/releases/tag/v0.3.0?source=update",
            "https://github.com/ergohaven/entropy/releases/download/../../../../attacker/repo/releases/download/v1/payload.exe",
            "https://github.com/ergohaven/entropy/releases/download/%2e%2e/%2e%2e/%2e%2e/%2e%2e/attacker/repo/releases/download/v1/payload.exe",
            "https://github.com/ergohaven/entropy/releases/download/..\\..\\..\\../attacker/repo/releases/download/v1/payload.exe",
        ] {
            assert!(!is_trusted_release_url(url), "{url}");
        }
    }

    #[test]
    fn refuses_untrusted_url_without_launching() {
        let mut launched = false;
        assert!(!open_trusted_release_url(
            "file:///C:/Windows/System32/calc.exe",
            |_| {
                launched = true;
                true
            }
        ));
        assert!(!launched);
    }

    #[test]
    fn forwards_trusted_url_to_launcher() {
        let trusted_url = "https://github.com/ergohaven/rmk/releases/tag/v0.1.6";
        let mut launched_url = None;

        assert!(open_trusted_release_url(trusted_url, |url| {
            launched_url = Some(url.to_owned());
            true
        }));
        assert_eq!(launched_url.as_deref(), Some(trusted_url));
    }

    #[test]
    fn maps_all_fourteen_production_profiles() {
        let profiles = [
            (0x0036, false, "op36"),
            (0x0044, false, "imperial44"),
            (0x0070, false, "k03"),
            (0x00BE, false, "velvet"),
            (0x0036, true, "op36-qube"),
            (0x0044, true, "imperial44-qube"),
            (0x0070, true, "k03-qube"),
            (0x00BE, true, "velvet-qube"),
            (0x0074, false, "k04"),
            (0x0075, false, "k04-mini"),
            (0x0076, false, "k04-micro"),
            (0x0071, true, "k04-qube"),
            (0x0072, true, "k04-mini-qube"),
            (0x0073, true, "k04-micro-qube"),
        ];

        for (product_id, qube, expected_asset) in profiles {
            let target = rmk_firmware_release_target(
                ERGOHAVEN_VENDOR_ID,
                product_id,
                Some("0.1.6"),
                &serde_json::json!({}),
                qube,
                false,
            )
            .unwrap();
            assert_eq!(target.asset_prefix, expected_asset);
        }
    }

    #[test]
    fn standalone_trackballs_are_not_rmk_release_targets() {
        for product_id in [0x00C1, 0x00C2, 0x00C3] {
            assert!(rmk_firmware_release_target(
                ERGOHAVEN_VENDOR_ID,
                product_id,
                Some("0.1.6"),
                &serde_json::json!({}),
                false,
                false,
            )
            .is_none());
        }
    }

    #[test]
    fn does_not_mistake_qmk_k03_for_legacy_rmk() {
        assert!(rmk_firmware_release_target(
            ERGOHAVEN_VENDOR_ID,
            0x0070,
            Some("4.0.5"),
            &serde_json::json!({"firmware": {"name": "QMK"}}),
            false,
            false,
        )
        .is_none());
    }

    #[test]
    fn explicit_metadata_recognizes_future_rmk_and_overrides_catalog() {
        let target = rmk_firmware_release_target(
            ERGOHAVEN_VENDOR_ID,
            0x0070,
            Some("1.2.3"),
            &serde_json::json!({
                "firmware": {"name": "RMK"},
                "entropy": {"firmwareUpdate": {"asset": "K03-Future"}}
            }),
            false,
            false,
        )
        .unwrap();

        assert_eq!(target.asset_prefix, "k03-future");
        assert_eq!(target.current_version, "1.2.3");
    }

    #[test]
    fn rejects_invalid_explicit_asset_prefix() {
        assert!(rmk_firmware_release_target(
            ERGOHAVEN_VENDOR_ID,
            0x0070,
            Some("1.2.3"),
            &serde_json::json!({
                "firmware": {"name": "RMK"},
                "entropy": {"firmwareUpdate": {"asset": "../payload"}}
            }),
            false,
            false,
        )
        .is_none());
    }

    #[test]
    fn firmware_and_application_labels_accept_two_components() {
        for (label, expected) in [
            ("1.0", (1, 0, 0)),
            ("v1.10", (1, 10, 0)),
            ("2.0", (2, 0, 0)),
            ("4.2.0", (4, 2, 0)),
            ("1.1.2", (1, 1, 2)),
        ] {
            let version = parse_firmware_version(label).unwrap();
            assert_eq!((version.major, version.minor, version.patch), expected);
        }
        for invalid in ["1", "1.0.0.0", "01.0", "1.-1", "unknown"] {
            assert!(parse_firmware_version(invalid).is_none(), "{invalid}");
        }
        assert_eq!(parse_semver("1.0"), Some(semver::Version::new(1, 0, 0)));
        assert_eq!(
            compare_firmware_versions("1.0", "1.0.0"),
            VersionRelation::UpToDate
        );
        assert_eq!(
            compare_firmware_versions("1.9", "1.10"),
            VersionRelation::UpdateAvailable
        );
        assert_eq!(format_firmware_version(1, 0, 0), "1.0");
        assert_eq!(format_firmware_version(2, 0, 3), "2.0.3");
        assert_eq!(
            firmware_version_label(Some("1.0"), Some("1.0")),
            Some("1.0".into())
        );
        assert_eq!(
            firmware_version_label(Some("1.0"), Some("1.0.0")),
            Some("1.0.0".into())
        );
        assert_eq!(
            firmware_version_label(Some("4.2"), Some("4.2.0")),
            Some("4.2.0".into())
        );
        assert_eq!(
            firmware_version_label(Some("1.1"), Some("4.2.0")),
            Some("1.1".into())
        );
        assert_eq!(
            firmware_version_label(None, Some("1.0")),
            Some("1.0".into())
        );
    }

    #[test]
    fn qmk_numbering_reset_follows_published_history_not_the_larger_old_number() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Qmk,
            current_version: "4.2.0".into(),
            asset_prefix: "phenom_v1".into(),
        };
        let dated = |tag: &str, date: &str, asset: &str| {
            let mut release = release(tag, false, false, &[asset]);
            release.published_at = Some(date.into());
            release
        };
        let old = || dated("4.2.0", "2026-11-14T22:03:19Z", "4.2.0_phenom_v1.uf2");
        let new = || dated("1.0", "2026-11-27T15:08:59Z", "1.0_phenom_v1.uf2");
        let result = build_firmware_update_result(&target, vec![new(), old()]).unwrap();
        assert_eq!(result.latest_version, "1.0");
        assert_eq!(result.asset.name, "1.0_phenom_v1.uf2");
        assert_eq!(result.relation, VersionRelation::UpdateAvailable);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let old_alias = dated("v4.2", "2026-11-27T15:08:59Z", "v4.2_sm62_v1.uf2");
            let ambiguous = build_firmware_update_result(&target, vec![old(), old_alias, new()]).unwrap();
            assert_eq!(ambiguous.relation, VersionRelation::Unknown);
            assert!(!ambiguous.qmk_release_order.unwrap().permits_update(
                &parse_firmware_version(&target.current_version).unwrap(),
                "1.0",
            ));
        }

        let mut undated = dated("4.3.0", "2026-12-01T12:00:00Z", "4.3.0_phenom_v1.uf2");
        undated.published_at = None;
        let undated = build_firmware_update_result(&target, vec![undated]).unwrap();
        assert_eq!(undated.relation, VersionRelation::Unknown);
        assert!(undated.qmk_release_order.is_none());
        let installed = FirmwareReleaseTarget {
            current_version: "1.0.0".into(),
            ..target.clone()
        };
        assert_eq!(
            build_firmware_update_result(&installed, vec![old(), new()])
                .unwrap()
                .relation,
            VersionRelation::UpToDate
        );
        // A newer installed publication may have no matching asset in the
        // feed. An older candidate cannot become safe on numeric order alone.
        let mut newer_without_asset = new();
        newer_without_asset.assets.clear();
        let fallback = build_firmware_update_result(&installed, vec![old(), newer_without_asset])
            .unwrap();
        assert_eq!(fallback.latest_version, "4.2.0");
        assert_eq!(fallback.relation, VersionRelation::DevelopmentBuild);
        #[cfg(not(target_arch = "wasm32"))]
        assert!(!fallback.qmk_release_order.unwrap().permits_update(
            &parse_firmware_version(&installed.current_version).unwrap(),
            &fallback.latest_version,
        ));
        let explicit_patch = || dated("1.0.1", "2026-12-02T12:00:00Z", "1.0.1_phenom_v1.uf2");
        assert_eq!(
            build_firmware_update_result(&installed, vec![old(), explicit_patch(), new()])
                .unwrap()
                .latest_version,
            "1.0.1"
        );
        // Before the real 1.0 publication, draft/prerelease candidates cannot replace 4.2.0.
        for draft in [false, true] {
            let mut unpublished = new();
            unpublished.draft = draft;
            unpublished.prerelease = !draft;
            assert_eq!(
                build_firmware_update_result(&target, vec![old(), unpublished])
                    .unwrap()
                    .latest_version,
                "4.2.0"
            );
        }
        let future = FirmwareReleaseTarget {
            current_version: "2.0".into(),
            ..target
        };
        assert_eq!(
            build_firmware_update_result(&future, vec![old(), new()])
                .unwrap()
                .relation,
            VersionRelation::Unknown
        );
    }

    #[test]
    fn qmk_numbering_reset_does_not_infer_order_from_incomplete_dates() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Qmk,
            current_version: "4.2.0".into(),
            asset_prefix: "phenom_v1".into(),
        };
        let old = ("4.2.0", "2026-11-14T22:03:19Z");
        let new = ("1.0", "2026-11-27T15:08:59Z");
        for (releases, assetless) in [
            (vec![new], None),
            (vec![old, new, ("v4.2", "")], Some("v4.2")),
            (vec![old, ("1.0", "")], None),
            (vec![old, new, ("1.1", "")], None),
            (vec![("4.2.0", ""), ("1.0", "")], None),
        ] {
            let result = qmk_release_result_for_test(&target, &releases, assetless);
            assert_eq!(result.relation, VersionRelation::Unknown, "{releases:?}");
            assert!(!result.asset.url.is_empty());
            #[cfg(not(target_arch = "wasm32"))]
            assert!(!result.qmk_release_order.is_some_and(|order| {
                order.permits_update(&parse_firmware_version("4.2.0").unwrap(), &result.latest_version)
            }));
        }
    }

    #[test]
    fn qmk_numbering_reset_does_not_break_publication_ties_by_version_number() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Qmk,
            current_version: "4.1.0".into(),
            asset_prefix: "phenom_v1".into(),
        };
        let same_date = "2026-11-27T15:08:59Z";
        let older = ("4.1.0", "2026-11-14T22:03:19Z");
        let candidates = [older, ("4.2.0", same_date), ("1.0", same_date)];
        let result = qmk_release_result_for_test(&target, &candidates, None);
        assert_eq!(result.relation, VersionRelation::Unknown);
        assert!(result.qmk_release_order.is_none());
        assert!(!result.asset.url.is_empty());

        // An asset for a different revision or an alias of the same version
        // does not make two different updates eligible for this board.
        let assetless = qmk_release_result_for_test(&target, &candidates, Some("4.2.0"));
        assert_eq!(assetless.latest_version, "1.0");
        assert_eq!(assetless.relation, VersionRelation::UpdateAvailable);
        let aliases = [older, ("v1.0.0", same_date), ("1.0", same_date)];
        let equivalent = qmk_release_result_for_test(&target, &aliases, None);
        assert_eq!(equivalent.relation, VersionRelation::UpdateAvailable);
    }

    #[test]
    fn two_component_firmware_targets_keep_framework_and_package_names() {
        let qmk = firmware_release_target(
            ERGOHAVEN_VENDOR_ID,
            0x0052,
            Some("1.0"),
            &serde_json::json!({}),
            false,
            false,
        )
        .unwrap();
        assert_eq!(qmk.family, FirmwareReleaseFamily::Qmk);
        let rynk = rynk_firmware_release_target(
            ERGOHAVEN_VENDOR_ID,
            0x0074,
            Some("1.0"),
            &serde_json::json!({}),
            false,
        )
        .unwrap();
        let result = build_firmware_update_result(
            &rynk,
            vec![release(
                "v1.1",
                false,
                false,
                &["k04-v1.1.zip", "k04-vial-v1.1.zip"],
            )],
        )
        .unwrap();
        assert_eq!(result.latest_version, "v1.1");
        assert_eq!(result.asset.name, "k04-v1.1.zip");
        assert_eq!(result.relation, VersionRelation::UpdateAvailable);
    }

    #[test]
    fn selects_newest_stable_release_containing_exact_asset() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Rmk,
            current_version: "0.1.3".to_owned(),
            asset_prefix: "k03".to_owned(),
        };
        let releases = vec![
            release("v0.1.6", false, false, &["k04-v0.1.6.zip"]),
            release("v0.1.5", false, true, &["k03-v0.1.5.zip"]),
            release("v0.1.2", false, false, &["k03-v0.1.2.zip"]),
            release("v0.1.4", false, false, &["k03-v0.1.4.zip"]),
            release("v0.1.7", true, false, &["k03-v0.1.7.zip"]),
        ];

        let result = build_firmware_update_result(&target, releases).unwrap();

        assert_eq!(result.latest_version, "v0.1.4");
        assert_eq!(result.asset.name, "k03-v0.1.4.zip");
        assert_eq!(result.relation, VersionRelation::UpdateAvailable);
    }

    #[test]
    fn rynk_classic_usb_models_require_explicit_standalone_or_qube_identity() {
        for (product, standalone, qube) in [
            (0x0036, "op36", "op36-qube"),
            (0x0044, "imperial44", "imperial44-qube"),
            (0x0070, "k03", "k03-qube"),
            (0x00be, "velvet", "velvet-qube"),
        ] {
            for legacy_qube in [false, true] {
                for asset in [standalone, qube, "phenom"] {
                    let target = rynk_firmware_release_target(
                        ERGOHAVEN_VENDOR_ID,
                        product,
                        Some("0.3.0"),
                        &serde_json::json!({"entropy": {"firmwareUpdate": {"asset": asset}}}),
                        legacy_qube,
                    );
                    assert_eq!(
                        target.as_ref().map(|target| target.asset_prefix.as_str()),
                        (asset != "phenom").then_some(asset),
                    );
                }
                assert!(rynk_firmware_release_target(
                    ERGOHAVEN_VENDOR_ID,
                    product,
                    Some("0.3.0"),
                    &serde_json::json!({}),
                    legacy_qube,
                ).is_none());
            }
        }
    }

    #[test]
    fn a_rynk_board_takes_only_rynk_packages() {
        let target = rynk_firmware_release_target(
            ERGOHAVEN_VENDOR_ID,
            0x0072,
            Some("0.3.0"),
            &serde_json::json!({
                "firmware": {"name": "RMK"},
                "entropy": {"firmwareUpdate": {"asset": "k04-mini-qube"}}
            }),
            true,
        )
        .unwrap();
        let vial_releases = || {
            vec![
                release("v0.2.0", false, false, &["k04-mini-qube-v0.2.0.zip"]),
                release("v0.4.0", false, false, &["k04-mini-qube-vial-v0.4.0.zip"]),
            ]
        };

        assert!(
            build_firmware_update_result(&target, vial_releases()).is_none(),
            "a Vial package is no update for a Rynk board"
        );

        let legacy = build_firmware_update_result(
            &target,
            vec![release(
                "v0.2.1",
                false,
                false,
                &["k04-mini-qube-v0.2.1.zip", "k04-mini-qube-rynk-v0.2.1.zip"],
            )],
        )
        .unwrap();
        assert_eq!(legacy.asset.name, "k04-mini-qube-rynk-v0.2.1.zip");

        let mut releases = vial_releases();
        releases.push(release(
            "v0.3.1",
            false,
            false,
            &["k04-mini-qube-v0.3.1.zip", "k04-mini-qube-vial-v0.3.1.zip"],
        ));
        let result = build_firmware_update_result(&target, releases).unwrap();

        assert_eq!(result.asset.name, "k04-mini-qube-v0.3.1.zip");
        assert_eq!(result.relation, VersionRelation::UpdateAvailable);
    }

    #[test]
    fn k04_030_packages_match_each_rynk_model_and_topology() {
        let assets = [
            "k04-v0.3.0.zip",
            "k04-mini-v0.3.0.zip",
            "k04-micro-v0.3.0.zip",
            "k04-qube-v0.3.0.zip",
            "k04-mini-qube-v0.3.0.zip",
            "k04-micro-qube-v0.3.0.zip",
            "k04-micro-vial-v0.3.0.zip",
        ];
        for (pid, qube, expected) in [
            (0x0074, false, assets[0]),
            (0x0075, false, assets[1]),
            (0x0076, false, assets[2]),
            (0x0071, true, assets[3]),
            (0x0072, true, assets[4]),
            (0x0073, true, assets[5]),
        ] {
            let target = rynk_firmware_release_target(
                ERGOHAVEN_VENDOR_ID,
                pid,
                Some("0.3.0"),
                &serde_json::json!({}),
                qube,
            )
            .unwrap();
            let result = build_firmware_update_result(
                &target,
                vec![
                    release("v0.3.0", false, false, &assets),
                    release("v0.4.0", false, true, &["k04-mini-v0.4.0.zip"]),
                ],
            )
            .expect("published RMK 0.3.0 contains the native Rynk package");
            assert_eq!(result.asset.name, expected);
            assert_eq!(result.latest_version, "v0.3.0");
            assert_eq!(result.relation, VersionRelation::UpToDate);
        }
    }

    #[test]
    fn vial_downloads_choose_explicit_variants_after_rmk_030() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Rmk,
            current_version: "0.2.0".into(),
            asset_prefix: "k04-micro".into(),
        };
        let result = build_firmware_update_result(
            &target,
            vec![release(
                "v0.3.0",
                false,
                false,
                &["k04-micro-v0.3.0.zip", "k04-micro-vial-v0.3.0.zip"],
            )],
        )
        .unwrap();
        assert_eq!(result.asset.name, "k04-micro-vial-v0.3.0.zip");
        assert!(build_firmware_update_result(
            &target,
            vec![release("v0.3.0", false, false, &["k04-micro-v0.3.0.zip"],)]
        )
        .is_none());
    }

    #[test]
    fn reports_no_firmware_package_when_no_release_contains_asset() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Rmk,
            current_version: "0.1.6".to_owned(),
            asset_prefix: "missing-package".to_owned(),
        };

        assert!(build_firmware_update_result(
            &target,
            vec![release("v0.1.6", false, false, &["k04-v0.1.6.zip"])]
        )
        .is_none());
    }

    #[test]
    fn downloads_keep_two_component_release_tags() {
        for (family, prefix, tag, asset) in [
            (FirmwareReleaseFamily::Qmk, "phenom_v1", "4.1", "4.1_phenom_v1.uf2"),
            (FirmwareReleaseFamily::Rmk, "k04", "v0.2", "k04-v0.2.zip"),
            (FirmwareReleaseFamily::Rmk, "k04", "v0.3", "k04-vial-v0.3.zip"),
        ] {
            let target = FirmwareReleaseTarget {
                family,
                current_version: "0.1".into(),
                asset_prefix: prefix.into(),
            };
            let result =
                build_firmware_update_result(&target, vec![release(tag, false, false, &[asset])])
                    .unwrap();
            assert_eq!(result.asset.name, asset);
            assert_eq!(result.latest_version, tag);
        }
    }

    #[test]
    fn qmk_phenoms_offer_their_exact_qmk_packages() {
        let assets = [
            "4.2.0_phenom_v1.uf2",
            "4.2.0_phenom_mini_v1.uf2",
            "4.2.0_phenom_micro_v1.uf2",
            "phenom-v0.3.0.zip",
        ];
        for (pid, legacy_asset, expected) in [
            (0x0052, "phenom_v1", assets[0]),
            (0x0053, "phenom_mini_v1", assets[1]),
            (0x0054, "phenom_micro_v1", assets[2]),
        ] {
            let target = firmware_release_target(
                ERGOHAVEN_VENDOR_ID,
                pid,
                Some("4.0.5"),
                &serde_json::json!({
                    "entropy": { "firmwareUpdate": { "family": "qmk", "asset": legacy_asset } }
                }),
                false,
                false,
            )
            .unwrap();
            assert_eq!(target.family, FirmwareReleaseFamily::Qmk);
            assert_eq!(target.current_version, "4.0.5");
            let mut installed = release("4.0.5", false, false, &[]);
            installed.published_at = Some("2026-11-01T12:00:00Z".into());
            let mut latest = release("4.2.0", false, false, &assets);
            latest.published_at = Some("2026-11-14T22:03:19Z".into());
            let result = build_firmware_update_result(
                &target,
                vec![
                    installed,
                    latest,
                    release("4.3.0", false, false, &["phenom-v0.3.0.zip"]),
                    release("4.4.0", false, true, &["4.4.0_phenom_v1.uf2"]),
                ],
            )
            .unwrap();
            assert_eq!(result.asset.name, expected);
            assert_eq!(result.latest_version, "4.2.0");
            assert_eq!(result.relation, VersionRelation::UpdateAvailable);
            assert!(is_trusted_release_url(&result.asset.url));
        }
    }

    #[test]
    fn native_phenom_updates_stay_on_rmk_and_legacy_migration_is_manual() {
        for (pid, asset, archive) in [
            (0x0052, "phenom_v1", "phenom"),
            (0x0053, "phenom_mini_v1", "phenom-mini"),
            (0x0054, "phenom_micro_v1", "phenom-micro"),
        ] {
            let definition = serde_json::json!({
                "firmware": { "name": "RMK" },
                "entropy": { "firmwareUpdate": { "asset": archive } }
            });
            let native = rynk_firmware_release_target(
                ERGOHAVEN_VENDOR_ID,
                pid,
                Some("0.3.0"),
                &definition,
                false,
            )
            .unwrap();
            let vial = firmware_release_target(
                ERGOHAVEN_VENDOR_ID,
                pid,
                Some("9.0.0"),
                &definition,
                false,
                true,
            )
            .unwrap();
            assert_eq!(native.family, FirmwareReleaseFamily::Rynk);
            assert_eq!(native.asset_prefix, archive);
            let native_asset = format!("{archive}-v0.3.1.zip");
            let native_result = build_firmware_update_result(
                &native,
                vec![release("v0.3.1", false, false, &[&native_asset])],
            ).unwrap();
            assert_eq!(native_result.relation, VersionRelation::UpdateAvailable);
            assert_eq!(vial.family, FirmwareReleaseFamily::QmkMigration);
            assert_eq!(vial.current_version, "9.0.0");
            assert_eq!(vial.asset_prefix, asset);
            let expected = format!("4.2.0_{asset}.uf2");
            let result = build_firmware_update_result(
                &vial,
                vec![release(
                    "4.2.0",
                    false,
                    false,
                    &[&expected, "phenom-v0.3.0.zip"],
                )],
            )
            .unwrap();
            assert_eq!(result.asset.name, expected);
            assert_eq!(result.relation, VersionRelation::UpdateAvailable);
            assert!(rmk_firmware_release_target(
                ERGOHAVEN_VENDOR_ID,
                pid,
                Some("0.3.0"),
                &definition,
                false,
                true,
            )
            .is_none());
        }
    }

    #[test]
    fn other_qmk_keyboards_keep_their_qmk_package() {
        let target = firmware_release_target(
            ERGOHAVEN_VENDOR_ID,
            0x0031,
            Some("4.0.6"),
            &serde_json::json!({}),
            false,
            false,
        )
        .unwrap();
        assert_eq!(target.family, FirmwareReleaseFamily::Qmk);
        let mut installed = release("4.0.6", false, false, &[]);
        installed.published_at = Some("2026-11-01T12:00:00Z".into());
        let mut latest = release(
            "4.1.0",
            false,
            false,
            &["4.1.0_planeta_v1.uf2", "4.1.0_planeta_v2.uf2"],
        );
        latest.html_url = "https://github.com/ergohaven/vial-qmk/releases/tag/4.1.0".into();
        latest.published_at = Some("2026-11-02T12:00:00Z".into());
        let result = build_firmware_update_result(&target, vec![installed, latest]).unwrap();
        assert_eq!(result.asset.name, "4.1.0_planeta_v2.uf2");
        assert_eq!(result.relation, VersionRelation::UpdateAvailable);
        assert!(is_trusted_release_url(&result.release_url));
    }

    #[test]
    fn qmk_shared_usb_ids_use_exact_usb_product_or_sensor_identity() {
        let no_override = serde_json::json!({});
        for (pid, usb_product, asset) in [
            (0x0070, "K:03 v1/v2", "k03_v1_v2"),
            (0x0070, "K:03 v3/v4", "k03_v3_v4"),
            (0x0051, "HPD v2 enc/ball", "hpd_v2_enc_ball"),
            (0x0061, "Velvet v3", "velvet_v3"),
            (0x0080, "Imperial44 v1/v2", "imperial44_v1_v2"),
            (0x00a1, "K:03 PRO v1 65mm", "k03pro_65mm_v1"),
        ] {
            let target = firmware_release_target_for_usb(
                ERGOHAVEN_VENDOR_ID, pid, Some("4.1.0"), &no_override, false, false, Some(usb_product),
            ).unwrap();
            assert_eq!(target.family, FirmwareReleaseFamily::Qmk);
            assert_eq!(target.asset_prefix, asset);
        }
        let conflicting = serde_json::json!({
            "entropy": { "firmwareUpdate": { "family": "qmk", "asset": "k03_v1_v2" } }
        });
        assert!(firmware_release_target_for_usb(
            ERGOHAVEN_VENDOR_ID, 0x0070, Some("4.1.0"), &conflicting, false, false, Some("K:03 v3/v4"),
        ).is_none());

        let v2 = serde_json::json!({"layouts": {"labels": [
            ["DPI", "100", "200", "300", "400", "500", "600", "800", "1000",
                "1200", "1600", "2000", "2500", "3200", "4000", "5000"]
        ]}});
        let resolve_trackball = |definition| firmware_release_target_for_usb(
            ERGOHAVEN_VENDOR_ID, 0x0090, Some("4.1.0"), definition, false, false, Some("Trackball"),
        );
        assert_eq!(resolve_trackball(&v2).unwrap().asset_prefix, "trackball_v2");
        assert!(resolve_trackball(&no_override).is_none());
    }

    #[test]
    fn ambiguous_qmk_revision_and_unknown_version_are_not_guessed() {
        for (vendor, product, version) in [
            (0xE126, 0x0070, Some("4.0.6")),
            (0xE126, 0x0052, None),
            (0x1234, 0x0052, Some("4.0.6")),
            (0xE126, 0x0052, Some("unknown")),
        ] {
            assert!(firmware_release_target(
                vendor,
                product,
                version,
                &serde_json::json!({}),
                false,
                false
            )
            .is_none());
        }
    }

    #[test]
    fn legacy_explicit_rmk_asset_keeps_its_release_family_without_markers() {
        let definition = serde_json::json!({"entropy": {"firmwareUpdate": {"asset": "k04"}}});
        let legacy =
            rmk_firmware_release_target(0xE126, 0x0090, Some("1.0.0"), &definition, false, false)
                .unwrap();
        let current =
            firmware_release_target(0xE126, 0x0090, Some("1.0.0"), &definition, false, false)
                .unwrap();
        assert_eq!(current, legacy);
    }

    #[test]
    fn qmk_host_features_and_explicit_revision_keep_qmk_release_source() {
        let target = firmware_release_target(
            0xE126,
            0x0070,
            Some("4.0.6"),
            &serde_json::json!({"entropy": {"firmwareUpdate": {"asset": "k03_v3_v4", "family": "qmk"}}}),
            true,
            false,
        )
        .unwrap();
        assert_eq!(target.family, FirmwareReleaseFamily::Qmk);
        assert_eq!(target.asset_prefix, "k03_v3_v4");
    }

    #[test]
    fn explicit_firmware_family_is_validated_and_cannot_contradict_rmk_capabilities() {
        for family in [serde_json::json!("unknown"), serde_json::json!(true)] {
            assert!(firmware_release_target(0xE126, 0x0070, Some("4.0.6"),
                &serde_json::json!({"entropy": {"firmwareUpdate": {"asset": "k03_v3_v4", "family": family}}}),
                false, false).is_none());
        }
        let qmk = serde_json::json!({"entropy": {"firmwareUpdate": {"asset": "k03_v3_v4", "family": "qmk"}}});
        assert!(
            firmware_release_target(0xE126, 0x0070, Some("4.0.6"), &qmk, false, true).is_none()
        );
        let rmk =
            serde_json::json!({"entropy": {"firmwareUpdate": {"asset": "k04", "family": "rmk"}}});
        assert_eq!(
            firmware_release_target(0xE126, 0x0090, Some("1.0.0"), &rmk, false, false)
                .unwrap()
                .family,
            FirmwareReleaseFamily::Rmk
        );
    }

    #[test]
    fn ensure_keeps_completed_check_for_same_target() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Rmk,
            current_version: "0.1.6".to_owned(),
            asset_prefix: "k04".to_owned(),
        };
        let result = FirmwareUpdateCheckResult {
            latest_version: "v0.1.6".to_owned(),
            qmk_release_order: None,
            release_url: "https://github.com/ergohaven/rmk/releases/tag/v0.1.6".to_owned(),
            asset: UpdateAsset {
                name: "k04-v0.1.6.zip".to_owned(),
                url: "https://github.com/ergohaven/rmk/releases/download/v0.1.6/k04-v0.1.6.zip"
                    .to_owned(),
            },
            relation: VersionRelation::UpToDate,
        };
        let mut state = FirmwareUpdateCheckState::Ready {
            target: target.clone(),
            result,
        };

        ensure_firmware_update_check(&mut state, Some(target));

        assert!(matches!(state, FirmwareUpdateCheckState::Ready { .. }));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn disconnected_firmware_worker_preserves_target_and_reports_failure() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Rmk,
            current_version: "0.1.6".to_owned(),
            asset_prefix: "k04".to_owned(),
        };
        let (sender, receiver) = std::sync::mpsc::channel();
        drop(sender);
        let mut state = FirmwareUpdateCheckState::Checking {
            target: target.clone(),
            receiver,
        };

        poll_firmware_update_check(&mut state);

        assert!(matches!(
            state,
            FirmwareUpdateCheckState::Failed {
                target: ref failed_target,
                ref error,
            } if failed_target == &target && error == "Update check thread died"
        ));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn missing_firmware_asset_finishes_as_unavailable() {
        let target = FirmwareReleaseTarget {
            family: FirmwareReleaseFamily::Rmk,
            current_version: "0.1.6".to_owned(),
            asset_prefix: "missing-package".to_owned(),
        };
        let (sender, receiver) = std::sync::mpsc::channel();
        sender
            .send(FirmwareUpdateCheckOutcome::Unavailable)
            .unwrap();
        let mut state = FirmwareUpdateCheckState::Checking {
            target: target.clone(),
            receiver,
        };

        poll_firmware_update_check(&mut state);

        assert!(matches!(
            state,
            FirmwareUpdateCheckState::Unavailable {
                target: ref unavailable_target,
            } if unavailable_target == &target
        ));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn disconnected_update_worker_finishes_with_failure() {
        let (sender, receiver) = std::sync::mpsc::channel();
        drop(sender);
        let mut state = UpdateCheckState::Checking { receiver };

        poll_update_check(&mut state);

        assert!(matches!(
            state,
            UpdateCheckState::Failed(ref error) if error == "Update check thread died"
        ));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn pending_update_worker_stays_checking() {
        let (_sender, receiver) = std::sync::mpsc::channel();
        let mut state = UpdateCheckState::Checking { receiver };

        poll_update_check(&mut state);

        assert!(matches!(state, UpdateCheckState::Checking { .. }));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn failed_update_outcome_finishes_with_reported_error() {
        let (sender, receiver) = std::sync::mpsc::channel();
        sender
            .send(UpdateCheckOutcome::Failed("network unavailable".to_owned()))
            .unwrap();
        let mut state = UpdateCheckState::Checking { receiver };

        poll_update_check(&mut state);

        assert!(matches!(
            state,
            UpdateCheckState::Failed(ref error) if error == "network unavailable"
        ));
    }
}
