//! The Data Editor's two tools (`data-editor-forms.md`, Screen Cap and
//! Match Check): a picture of a search area, and what an item's icon
//! matches in one. They change nothing they list.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sqyre_domain::{
    kind, CoordRef, EntityId, EntityName, EntityRef, Item, MatchMethod, Percent, PlaneFlip,
};
use sqyre_persist::{InProgram, Library, Op, PicturedItem, PngImage};
use sqyre_ports::{
    capture_area, CaptureError, DesktopRect, Freshness, ImageBuf, RunCatalog, SearchError,
    SearchInput, SearchOutput,
};
use sqyre_ui::{ImageViewState, JobId, Jobs, MatchCheckState, Path};

use super::{ProgramId, Selection};
use crate::core::Core;
use crate::gate::Gate;
use crate::placement::{area_rect, PlaceCtx};
use crate::request::Request;
use crate::view::data::{DataSelection, DataTab};

/// The least time from one look at the screen to the next.
const LOOK_EVERY: Duration = Duration::from_millis(200);

/// What Match Check matches with: an Image Search's own settings, kept
/// only while Sqyre runs.
#[derive(Debug, Clone, PartialEq, sqyre_domain::Fields)]
pub struct MatchSettings {
    /// How closely the screen must match an item to count.
    #[field(kind = Bounded(Bounded::MATCH_TOLERANCE))]
    pub tolerance: f64,
    /// How much the screen and items are blurred before matching.
    #[field(kind = Bounded(Bounded::BLUR))]
    pub blur: i32,
    /// How much of the search crop's resolution is used for matching.
    #[field(label = "Match scale", kind = Bounded(Bounded::MATCH_SCALE_PERCENT))]
    pub match_scale_percent: Percent<i32>,
    /// The comparison used to score a match.
    #[field(label = "Method")]
    pub match_method: MatchMethod,
    /// Mirror the items before matching.
    pub plane_flip: PlaneFlip,
}

impl sqyre_domain::Unused for MatchSettings {}

impl Default for MatchSettings {
    fn default() -> Self {
        Self {
            tolerance: 0.95,
            blur: 0,
            match_scale_percent: Percent(100),
            match_method: MatchMethod::default(),
            plane_flip: PlaneFlip::default(),
        }
    }
}

/// Why a tool has no picture to show.
#[derive(Debug, Clone, thiserror::Error)]
enum ToolError {
    #[error("the search area's place is not known here: an edge is a variable, or its monitor is not connected")]
    Unplaced,
    #[error("the item has no icon to look for")]
    NoIcon,
    #[error(transparent)]
    Capture(#[from] CaptureError),
    #[error(transparent)]
    Search(#[from] SearchError),
    #[error("could not write the picture: {0}")]
    Encode(Arc<image::ImageError>),
}

/// A search area's picture.
pub(crate) struct Shot {
    area: EntityId<kind::SearchArea>,
    pub(crate) png: Arc<[u8]>,
}

#[derive(Default)]
pub struct ScreenCap {
    /// What the picture is saved as, and a new item called.
    pub(crate) name: String,
    pub(crate) shot: Option<Shot>,
    pub(crate) zoom: ImageViewState,
    /// What the last take or save came to.
    pub(crate) said: String,
    taking: Option<(EntityId<kind::SearchArea>, JobId)>,
    saving: Option<JobId>,
}

/// What one check is of. The same again gives the same on one picture.
#[derive(Clone, PartialEq)]
struct Asked {
    item: EntityId<kind::Item>,
    variant: EntityId<kind::Variant>,
    area: String,
    settings: MatchSettings,
}

/// A finished check, with the picture it was of.
pub(crate) struct Checked {
    asked: Asked,
    pub(crate) region: ImageBuf,
    pub(crate) output: SearchOutput,
}

impl Checked {
    pub(crate) fn settings(&self) -> &MatchSettings {
        &self.asked.settings
    }
}

#[derive(Default)]
pub struct MatchCheck {
    pub(crate) settings: MatchSettings,
    /// The search area looked in, as a reference.
    pub(crate) area: String,
    /// The picture stands still; settings are still checked on it.
    pub(crate) paused: bool,
    pub(crate) zoom: ImageViewState,
    pub(crate) state: MatchCheckState,
    pub(crate) checked: Option<Checked>,
    pub(crate) error: Option<String>,
    /// What failed, not to be tried again until it is asked for.
    failed: Option<Asked>,
    running: Option<(Asked, JobId)>,
    looked: Option<Instant>,
}

type CheckResult = Result<(ImageBuf, SearchOutput), ToolError>;

fn encode_png(image: &ImageBuf) -> Result<Arc<[u8]>, ToolError> {
    use image::ImageEncoder as _;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            image.rgb(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|error| ToolError::Encode(Arc::new(error)))?;
    Ok(png.into())
}

/// The search area a reference's text names.
fn area_named(wire: &str) -> Option<EntityRef<kind::SearchArea>> {
    match CoordRef::<kind::SearchArea>::parse(wire) {
        CoordRef::Entity(target) => Some(target.area),
        _ => None,
    }
}

/// Where Screen Cap's buttons and problems are.
pub fn screen_cap_path() -> Path {
    Path::named("screen-cap")
}

/// Where Match Check's buttons are.
pub fn match_check_path() -> Path {
    Path::named("match-check")
}

/// The two tools. What they show goes when something else is selected or
/// the library is loaded again; their settings stay.
#[derive(Default)]
pub(super) struct Tools {
    cap: ScreenCap,
    check: MatchCheck,
}

/// The tools as the page shows them.
pub(crate) struct Shown<'a> {
    pub(crate) cap: &'a mut ScreenCap,
    pub(crate) check: &'a mut MatchCheck,
}

/// The path of the search area `wire` names.
pub(crate) fn shot_area(library: &Library, wire: &str) -> Option<Path> {
    let area = area_named(wire)?;
    let program = library.programs().id(area.program.key())?;
    let (_, held) = library.programs().by_id(program)?;
    let mut recordings = held.coordinates.values();
    let area = recordings.find_map(|recorded| recorded.search_areas.id(area.name.key()))?;
    Some(DataSelection::SearchArea(area).path(program))
}

/// Where a search area is on the desktop now.
fn search_area_rect(core: &Core, area: &EntityRef<kind::SearchArea>) -> Option<DesktopRect> {
    let library = core.library.handle.library();
    area_rect(library, area, &PlaceCtx::now(core))
}

impl Tools {
    /// Start what the tool of `tab` needs. Called as it is drawn, so a
    /// window nobody can see looks at nothing.
    pub(super) fn run(&mut self, core: &Core, tab: DataTab, selection: &Selection) {
        if tab == DataTab::ScreenCap {
            let Some(DataSelection::SearchArea(area)) = selection.entity else {
                return;
            };
            let have = self.cap.shot.as_ref().map(|shot| shot.area);
            if have != Some(area) && self.cap.said.is_empty() {
                self.cap.take(core, selection);
            }
        } else if tab == DataTab::MatchCheck {
            self.check.look(core, selection);
        }
    }

    /// Another entity or tab was selected, or the library was loaded again:
    /// what a tool said was of the last.
    pub(super) fn reset(&mut self) {
        self.cap.said.clear();
        self.cap.shot = None;
        self.check.error = None;
        self.check.failed = None;
    }

    /// Take what the tools' jobs finished.
    pub(super) fn poll(&mut self, core: &Core, selection: &Selection) {
        self.cap.poll(&core.platform.jobs, selection);
        self.check.poll(&core.platform.jobs);
    }

    /// Do what the button `field` of a tool says, and give back what it asks
    /// of the rest of the app.
    pub(super) fn edited(
        &mut self,
        core: &mut Core,
        gate: &Gate,
        selection: &Selection,
        field: &str,
    ) -> Vec<Request> {
        match field {
            "take" => self.cap.take(core, selection),
            "pick" => return vec![Request::PickShotArea],
            "save" => self.cap.save(core),
            "folder" => ScreenCap::reveal_folder(core),
            "new-item" => self.cap.make_item(core, gate, selection),
            "pause" => self.check.paused = true,
            "resume" => self.check.resume(),
            // A name or a setting: read when it is used.
            _ => {}
        }
        Vec::new()
    }

    pub(super) fn view(&mut self) -> Shown<'_> {
        Shown {
            cap: &mut self.cap,
            check: &mut self.check,
        }
    }
}

impl ScreenCap {
    /// What is under way.
    pub(crate) fn working(&self) -> Option<&'static str> {
        match (&self.taking, &self.saving) {
            (Some(_), _) => Some("Taking the picture…"),
            (None, Some(_)) => Some("Saving the picture…"),
            (None, None) => None,
        }
    }

    /// Take the selected search area's picture.
    fn take(&mut self, core: &Core, selection: &Selection) {
        let Some(DataSelection::SearchArea(id)) = selection.entity else {
            return;
        };
        if self.taking.is_some() {
            return;
        }
        let library = core.library.handle.library();
        let program = selection
            .program
            .and_then(|id| library.programs().by_id(id));
        let Some((program_name, program)) = program else {
            return;
        };
        let mut recordings = program.coordinates.values();
        let area = recordings.find_map(|recorded| recorded.search_areas.by_id(id));
        let Some((name, _)) = area else {
            return;
        };
        if self.name.trim().is_empty() {
            self.name = name.as_str().to_string();
        }
        self.said.clear();
        let area = EntityRef::new(program_name.as_str(), name.as_str());
        let Some(rect) = search_area_rect(core, &area) else {
            self.said = ToolError::Unplaced.to_string();
            return;
        };
        let capturer = core.platform.adapters.capturer.clone();
        let job = core.platform.jobs.spawn(move || {
            let taken = capture_area(&*capturer, rect, Freshness::Fresh)?;
            encode_png(&taken.image)
        });
        self.taking = Some((id, job));
    }

    /// Save the picture as a file, beside the rest of the data.
    fn save(&mut self, core: &Core) {
        let (Some(shot), None) = (&self.shot, self.saving) else {
            return;
        };
        let (data, name) = (core.library.data_dir.clone(), self.shot_name());
        let png = shot.png.clone();
        let save = move || data.save_screen_cap(&name, &png, std::time::SystemTime::now());
        self.saving = Some(core.platform.jobs.spawn(save));
    }

    fn reveal_folder(core: &Core) {
        let folder = core.library.data_dir.screen_caps();
        if let Err(error) = std::fs::create_dir_all(&folder) {
            core.report.error(screen_cap_path(), error.to_string());
            return;
        }
        core.reveal(&folder, screen_cap_path());
    }

    fn shot_name(&self) -> String {
        match self.name.trim() {
            "" => "Screen Cap".to_string(),
            name => name.to_string(),
        }
    }

    /// Make an item of the picture: its Original icon, in one step.
    fn make_item(&mut self, core: &mut Core, gate: &Gate, selection: &Selection) {
        let library = core.library.handle.library();
        let program = selection.makes_in();
        let target = program.and_then(|id| library.target(id));
        let (Some(shot), Some(target)) = (&self.shot, target) else {
            return;
        };
        if !gate.may_change() {
            return;
        }
        let place = InProgram::<kind::Item> {
            program: target,
            at: (),
            name: EntityName::new(self.shot_name()),
        };
        let made = PicturedItem {
            item: Item::default(),
            original: PngImage::png(shot.png.clone()),
        };
        // A taken name got a counter.
        let named = core.commit_new(Op::create(place, made), &screen_cap_path(), |library| {
            let program = program.and_then(|id| library.programs().by_id(id));
            let items = program.map(|(_, program)| program.items.entries());
            let items = items.into_iter().flatten();
            items
                .map(|(_, name, _)| name.as_str().to_string())
                .collect()
        });
        if let Some(name) = named {
            self.said = format!("Made the item {name}");
        }
    }

    fn poll(&mut self, jobs: &Jobs, selection: &Selection) {
        if let Some((area, job)) = self.taking.take_if(|(_, job)| jobs.is_done(*job)) {
            let taken = jobs.drain::<Result<Arc<[u8]>, ToolError>>(job);
            // Another area may have been selected since.
            if selection.entity == Some(DataSelection::SearchArea(area)) {
                match taken {
                    Some(Ok(png)) => self.shot = Some(Shot { area, png }),
                    Some(Err(error)) => self.said = error.to_string(),
                    None => self.said = "Taking the picture failed".into(),
                }
            }
        }
        if let Some(job) = self.saving.take_if(|job| jobs.is_done(*job)) {
            self.said = match jobs.drain::<sqyre_persist::Result<PathBuf>>(job) {
                Some(Ok(path)) => format!("Saved {}", path.display()),
                Some(Err(error)) => format!("Could not save the picture: {error}"),
                None => "Saving the picture failed".into(),
            };
        }
    }
}

impl MatchCheck {
    /// Whether the first result is still to come. The looks after it only
    /// replace what shows.
    pub(crate) fn first_look(&self) -> bool {
        self.running.is_some() && self.checked.is_none()
    }

    fn poll(&mut self, jobs: &Jobs) {
        let Some((asked, job)) = self.running.take_if(|(_, job)| jobs.is_done(*job)) else {
            return;
        };
        match jobs.drain::<CheckResult>(job) {
            Some(Ok((region, output))) => {
                self.error = None;
                self.failed = None;
                self.checked = Some(Checked {
                    asked,
                    region,
                    output,
                });
                self.state.invalidate();
            }
            failed => {
                self.error = Some(match failed {
                    Some(Err(error)) => error.to_string(),
                    _ => "The check failed".to_string(),
                });
                // Not again by itself: the desktop may ask each time.
                self.failed = Some(asked);
            }
        }
    }

    /// Match again: go on looking at the screen, and try what failed.
    fn resume(&mut self) {
        self.paused = false;
        self.failed = None;
    }

    /// Look again, unless nothing would come of it: a paused picture is
    /// matched again only with something new.
    fn look(&mut self, core: &Core, selection: &Selection) {
        let (Some(DataSelection::Item(item)), Some(variant)) =
            (selection.entity, selection.variant)
        else {
            self.checked = None;
            return;
        };
        if self.running.is_some() || self.area.is_empty() {
            return;
        }
        let asked = Asked {
            item,
            variant,
            area: self.area.clone(),
            settings: self.settings.clone(),
        };
        if self.failed.as_ref() == Some(&asked) {
            return;
        }
        let last = self.checked.as_ref().filter(|_| self.paused);
        let frozen = last.filter(|last| last.asked.area == asked.area);
        if frozen.is_some_and(|last| last.asked == asked) {
            return;
        }
        let frozen = frozen.map(|last| last.region.clone());
        let started = self.start(core, selection.program, &asked, frozen);
        let other = |last: &Checked| last.asked.item != item || last.asked.variant != variant;
        if self.checked.as_ref().is_some_and(other) {
            self.checked = None;
        }
        match started {
            Ok(job) => self.running = Some((asked, job)),
            Err(error) => {
                self.error = Some(error.to_string());
                self.failed = Some(asked);
            }
        }
    }

    fn start(
        &mut self,
        core: &Core,
        program: Option<ProgramId>,
        asked: &Asked,
        frozen: Option<ImageBuf>,
    ) -> Result<JobId, ToolError> {
        let library = core.library.handle.library();
        let program = program.and_then(|id| library.programs().by_id(id));
        let found = program.and_then(|(name, program)| {
            let (item_name, item) = program.items.by_id(asked.item)?;
            let at = library
                .variants(asked.item)?
                .entries()
                .position(|(id, _, ())| id == asked.variant)?;
            let catalog = &core.library.catalog;
            let icon = catalog
                .variant_files(name.key(), item_name.key())
                .into_iter()
                .nth(at)?;
            Some((icon, program.mask_of(item).cloned()))
        });
        let (icon, mask) = found.ok_or(ToolError::NoIcon)?;
        let rect = area_named(&asked.area)
            .and_then(|area| search_area_rect(core, &area))
            .ok_or(ToolError::Unplaced)?;
        let now = Instant::now();
        let wait = match (&frozen, self.looked) {
            (None, Some(last)) => LOOK_EVERY.saturating_sub(now - last),
            _ => Duration::ZERO,
        };
        self.looked = Some(now + wait);
        let capturer = core.platform.adapters.capturer.clone();
        let templates = core.platform.adapters.templates.clone();
        let settings = asked.settings.clone();
        let options = core.settings.value.runtime.run_options();
        let close_distance = options.close_match_distance;
        Ok(core.platform.jobs.spawn(move || -> CheckResult {
            std::thread::sleep(wait);
            let region = match frozen {
                Some(region) => region,
                None => capture_area(&*capturer, rect, Freshness::Latest)?.image,
            };
            let output = templates.search(&SearchInput {
                region: &region,
                template: &icon,
                mask: mask.as_ref(),
                blur: u32::try_from(settings.blur).unwrap_or(0),
                flip: settings.plane_flip,
                method: settings.match_method,
                scale: Percent(u32::try_from(settings.match_scale_percent.0).unwrap_or(100)),
                threshold: settings.tolerance,
                close_distance,
            })?;
            Ok((region, output))
        }))
    }
}

#[cfg(test)]
mod tests;
