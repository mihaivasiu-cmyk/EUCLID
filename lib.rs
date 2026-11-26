use nih_plug::prelude::*;
use std::sync::Arc;

struct EuclidEight {
    params: Arc<EuclidParams>,
}

#[derive(Params)]
struct EuclidParams {
    #[id = "pulses_0"]
    pulses_0: IntParam,
    #[id = "steps_0"]
    steps_0: IntParam,
}

impl Default for EuclidParams {
    fn default() -> Self {
        Self {
            pulses_0: IntParam::new("Pulses 1", 4, IntRange::Linear { min: 0, max: 16 }),
            steps_0: IntParam::new("Steps 1", 16, IntRange::Linear { min: 1, max: 32 }),
        }
    }
}

impl Default for EuclidEight {
    fn default() -> Self {
        Self {
            params: Arc::new(EuclidParams::default()),
        }
    }
}

impl Plugin for EuclidEight {
    const NAME: &'static str = "Euclid Eight";
    const VENDOR: &'static str = "Euclid";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = "0.1.0";

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    type BackgroundTask = ();
    type SysExMessage = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn process(
        &mut self,
        _buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        ProcessStatus::Normal
    }
}

impl Vst3Plugin for EuclidEight {
    const VST3_CLASS_ID: [u8; 16] = *b"EuclidEight00001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth];
}

nih_export_vst3!(EuclidEight);


