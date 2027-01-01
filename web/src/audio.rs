//! Pure-Rust Web Audio multi-track synthesizer for Vellum Studio DAW.
//! Drives 5 independent musical stems (Drums, Bass, Lead, Pad, Vox) + Master bus
//! directly from `app.daw_faders`, `app.daw_solo`, `app.daw_mute`, `app.spectrum_playing`,
//! and `app.spectrum_bpm`, and feeds live FFT spectrum bins back to `SpectrumAnalyzerPass`.

use web_sys::{
    AnalyserNode, AudioBuffer, AudioContext, AudioContextState, BiquadFilterType, GainNode,
    OscillatorType,
};

/// Real-time 5-stem studio synthesizer backed by `web_sys::AudioContext`.
pub struct DawAudioEngine {
    ctx: Option<AudioContext>,
    stem_gains: [Option<GainNode>; 5],
    master_gain: Option<GainNode>,
    analyser: Option<AnalyserNode>,
    noise_buf: Option<AudioBuffer>,
    fft_bytes: Vec<u8>,

    enabled: bool,
    step_index: u32,
    next_step_time: f64,
    stem_peaks: [f32; 6],
}

impl Default for DawAudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl DawAudioEngine {
    pub fn new() -> Self {
        Self {
            ctx: None,
            stem_gains: [None, None, None, None, None],
            master_gain: None,
            analyser: None,
            noise_buf: None,
            fft_bytes: vec![0u8; 64],
            enabled: false,
            step_index: 0,
            next_step_time: 0.0,
            stem_peaks: [0.0; 6],
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Creates/unlocks the browser `AudioContext` synchronously inside a user gesture
    /// (`pointerdown` / `touchend`), required by iOS Safari & Chrome autoplay rules.
    pub fn set_enabled(&mut self, enable: bool) -> Result<bool, String> {
        if !enable {
            self.enabled = false;
            if let Some(ctx) = &self.ctx {
                let _ = ctx.suspend();
            }
            return Ok(false);
        }

        if self.ctx.is_none() {
            self.init_graph()?;
        }
        if let Some(ctx) = &self.ctx {
            let _ = ctx.resume();
            self.next_step_time = ctx.current_time() + 0.04;
        }
        self.enabled = true;
        Ok(true)
    }

    fn init_graph(&mut self) -> Result<(), String> {
        let ctx = AudioContext::new().map_err(|e| format!("AudioContext::new failed: {e:?}"))?;

        let master = ctx
            .create_gain()
            .map_err(|e| format!("create_gain failed: {e:?}"))?;
        master.gain().set_value(0.62);

        let comp = ctx
            .create_dynamics_compressor()
            .map_err(|e| format!("create_dynamics_compressor failed: {e:?}"))?;
        comp.threshold().set_value(-14.0);
        comp.knee().set_value(18.0);
        comp.ratio().set_value(5.0);
        comp.attack().set_value(0.004);
        comp.release().set_value(0.14);

        let analyser = ctx
            .create_analyser()
            .map_err(|e| format!("create_analyser failed: {e:?}"))?;
        analyser.set_fft_size(128);
        analyser.set_smoothing_time_constant(0.76);
        self.fft_bytes = vec![0u8; analyser.frequency_bin_count() as usize];

        master
            .connect_with_audio_node(&comp)
            .map_err(|e| format!("connect comp failed: {e:?}"))?;
        comp.connect_with_audio_node(&analyser)
            .map_err(|e| format!("connect analyser failed: {e:?}"))?;
        analyser
            .connect_with_audio_node(&ctx.destination())
            .map_err(|e| format!("connect destination failed: {e:?}"))?;

        // 5 independent stem buses routed into Master
        for slot in &mut self.stem_gains {
            let g = ctx
                .create_gain()
                .map_err(|e| format!("create stem gain failed: {e:?}"))?;
            g.gain().set_value(0.75);
            g.connect_with_audio_node(&master)
                .map_err(|e| format!("connect stem failed: {e:?}"))?;
            *slot = Some(g);
        }

        // Pre-bake 0.5s white noise buffer once for crisp 909 snare & hi-hat transients
        let sr = ctx.sample_rate().max(22_050.0);
        let len = (sr * 0.5) as u32;
        if let Ok(buf) = ctx.create_buffer(1, len, sr) {
            let mut noise = vec![0.0f32; len as usize];
            let mut seed: u32 = 0x5EED_CAFE;
            for s in &mut noise {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *s = ((seed >> 8) as f32 / 8_388_608.0) - 1.0;
            }
            let _ = buf.copy_to_channel(&noise, 0);
            self.noise_buf = Some(buf);
        }

        self.master_gain = Some(master);
        self.analyser = Some(analyser);
        self.next_step_time = ctx.current_time() + 0.04;
        self.ctx = Some(ctx);
        Ok(())
    }

    /// Updates channel gains smoothly, schedules upcoming 16th-note audio steps in lookahead
    /// using the live editable 16-step pattern matrix, and returns
    /// `(live_fft_bands, per_channel_vu_peaks, current_step_0_15)` when active.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        dt: f32,
        playing: bool,
        bpm: f32,
        faders: [f32; 6],
        solo: [bool; 6],
        mute: [bool; 6],
        pattern: &[[bool; 16]; 4],
    ) -> Option<([f32; 32], [f32; 6], usize)> {
        // Decay visual VU peaks smoothly
        let decay = (-dt * 7.5).exp();
        for p in &mut self.stem_peaks {
            *p *= decay;
        }

        if !self.enabled {
            return None;
        }
        let ctx = self.ctx.as_ref()?;
        let now = ctx.current_time();

        // Sync gain levels smoothly (20ms time constant -> zero zipper clicks)
        let any_solo = solo.iter().take(5).any(|&s| s);
        let mut audible = [false; 6];
        for i in 0..5 {
            audible[i] = !mute[i] && (!any_solo || solo[i]);
            let target = if playing && audible[i] {
                faders[i].clamp(0.0, 1.0).powf(1.65)
            } else {
                0.0
            };
            if let Some(g) = &self.stem_gains[i] {
                let _ = g.gain().set_target_at_time(target, now, 0.02);
            }
        }
        audible[5] = !mute[5];
        let master_target = if playing && audible[5] {
            faders[5].clamp(0.0, 1.0).powf(1.5) * 0.72
        } else {
            0.0
        };
        if let Some(mg) = &self.master_gain {
            let _ = mg.gain().set_target_at_time(master_target, now, 0.02);
        }

        // Schedule upcoming 16th notes in a 110ms lookahead window against hardware audio clock
        if playing && ctx.state() == AudioContextState::Running {
            let step_dur = 60.0 / (bpm.clamp(68.0, 180.0) as f64) / 4.0;
            if self.next_step_time < now - 0.15 {
                self.next_step_time = now + 0.02;
            }
            let horizon = now + 0.11;
            while self.next_step_time < horizon {
                let t = self.next_step_time;
                let step = self.step_index;
                self.schedule_step(step, t, step_dur, faders, audible, pattern);
                self.next_step_time += step_dur;
                self.step_index = self.step_index.wrapping_add(1);
            }
        }

        // Read real-time FFT frequency bins from AnalyserNode for our custom WGSL spectrum pass!
        let mut bands = [0.04f32; 32];
        if let Some(analyser) = &self.analyser {
            analyser.get_byte_frequency_data(&mut self.fft_bytes);
            let n = self.fft_bytes.len().max(1);
            for (i, slot) in bands.iter_mut().enumerate() {
                // Slight logarithmic frequency mapping so bass & mids span the 32 LED bars richly
                let norm = i as f32 / 31.0;
                let idx = ((norm.powf(1.35) * (n.saturating_sub(2)) as f32).round() as usize)
                    .min(n - 1);
                let idx2 = (idx + 1).min(n - 1);
                let raw = (self.fft_bytes[idx] as f32 * 0.65 + self.fft_bytes[idx2] as f32 * 0.35)
                    / 255.0;
                *slot = (raw * 1.18).clamp(0.03, 0.96);
            }
        }

        let current_step = (self.step_index.saturating_sub(1) % 16) as usize;
        Some((bands, self.stem_peaks, current_step))
    }

    fn schedule_step(
        &mut self,
        step: u32,
        t: f64,
        step_dur: f64,
        faders: [f32; 6],
        audible: [bool; 6],
        pattern: &[[bool; 16]; 4],
    ) {
        let s16 = (step % 16) as usize;
        let bar = ((step / 16) % 4) as usize;

        // 0. DRUMS: Driven by live interactive 16-step rows (0=Kick, 1=Snare, 2=Hi-Hat)
        if pattern[0][s16] {
            self.trigger_kick(t, if s16.is_multiple_of(4) { 1.0 } else { 0.78 });
            if audible[0] {
                self.stem_peaks[0] = self.stem_peaks[0].max((0.92 * faders[0]).min(0.98));
            }
        }
        if pattern[1][s16] {
            self.trigger_snare(t);
            if audible[0] {
                self.stem_peaks[0] = self.stem_peaks[0].max((0.86 * faders[0]).min(0.95));
            }
        }
        if pattern[2][s16] {
            self.trigger_hat(t, if s16 % 4 == 2 { 0.28 } else { 0.16 });
            if audible[0] {
                self.stem_peaks[0] = self.stem_peaks[0].max((0.48 * faders[0]).min(0.85));
            }
        }

        // 1. BASS: Rolling D-minor analog synth bassline driven by row 3 of the step sequencer
        // Bar progression: Dm | Bb | C | Am
        const BASS_ROOTS: [f32; 4] = [73.42, 58.27, 65.41, 55.00];
        const BASS_MULT: [f32; 16] = [
            1.0, 1.0, 1.0, 1.0, 1.189, 1.0, 1.5, 1.0, 1.0, 1.0, 1.189, 1.0, 1.335, 1.335, 1.5, 1.0,
        ];
        if pattern[3][s16] {
            let freq = BASS_ROOTS[bar] * BASS_MULT[s16];
            self.trigger_bass(t, freq, step_dur * 0.92);
            if audible[1] {
                self.stem_peaks[1] = self.stem_peaks[1].max((0.86 * faders[1]).min(0.96));
            }
        }

        // 2. LEAD: Sparkling melodic arpeggio (D minor pentatonic / 9th)
        const LEAD_NOTES: [[f32; 16]; 4] = [
            [293.66, 0.0, 349.23, 440.0, 0.0, 523.25, 0.0, 440.0, 587.33, 0.0, 523.25, 0.0, 440.0, 349.23, 0.0, 329.63],
            [233.08, 0.0, 293.66, 349.23, 0.0, 440.0, 0.0, 349.23, 523.25, 0.0, 440.0, 0.0, 349.23, 293.66, 0.0, 0.0],
            [261.63, 0.0, 329.63, 392.0, 0.0, 523.25, 0.0, 392.0, 587.33, 0.0, 523.25, 0.0, 392.0, 329.63, 0.0, 293.66],
            [220.0, 0.0, 261.63, 329.63, 0.0, 440.0, 0.0, 392.0, 349.23, 0.0, 329.63, 0.0, 293.63, 0.0, 261.63, 0.0],
        ];
        let lead_f = LEAD_NOTES[bar][s16];
        if lead_f > 0.0 {
            self.trigger_lead(t, lead_f, step_dur * 1.45);
            if audible[2] {
                self.stem_peaks[2] = self.stem_peaks[2].max((0.78 * faders[2]).min(0.92));
            }
        }

        // 3. PAD: Lush sustained 3-voice chord triggered at the top of each bar
        if s16 == 0 {
            const CHORDS: [[f32; 3]; 4] = [
                [293.66, 349.23, 440.00], // Dm
                [233.08, 293.66, 349.23], // Bb
                [261.63, 329.63, 392.00], // C
                [220.00, 261.63, 329.63], // Am
            ];
            self.trigger_pad_chord(t, CHORDS[bar], step_dur * 15.5);
            if audible[3] {
                self.stem_peaks[3] = self.stem_peaks[3].max((0.68 * faders[3]).min(0.88));
            }
        }

        // 4. VOX: Formant-filtered ethereal vocal synth chop on syncopated beats
        if s16 == 3 || s16 == 10 || (bar % 2 == 1 && s16 == 14) {
            const VOX_F: [f32; 4] = [587.33, 523.25, 659.25, 440.00];
            let vowel = if s16 == 10 { 1 } else { 0 };
            self.trigger_vox_chop(t, VOX_F[bar], vowel, step_dur * 1.8);
            if audible[4] {
                self.stem_peaks[4] = self.stem_peaks[4].max((0.80 * faders[4]).min(0.94));
            }
        }

        // 5. MASTER peak aggregate
        if audible[5] {
            let max_stem = self.stem_peaks[0..5]
                .iter()
                .copied()
                .fold(0.0f32, f32::max);
            self.stem_peaks[5] = self.stem_peaks[5].max((max_stem * faders[5] * 1.05).min(0.98));
        }
    }

    fn trigger_kick(&self, t: f64, vel: f32) {
        let (Some(ctx), Some(bus)) = (&self.ctx, &self.stem_gains[0]) else {
            return;
        };
        let (Ok(osc), Ok(env)) = (ctx.create_oscillator(), ctx.create_gain()) else {
            return;
        };
        osc.set_type(OscillatorType::Sine);
        let _ = osc.frequency().set_value_at_time(148.0, t);
        let _ = osc.frequency().exponential_ramp_to_value_at_time(44.0, t + 0.095);

        let _ = env.gain().set_value_at_time(0.001, t);
        let _ = env.gain().linear_ramp_to_value_at_time(0.82 * vel, t + 0.005);
        let _ = env.gain().exponential_ramp_to_value_at_time(0.001, t + 0.24);

        let _ = osc.connect_with_audio_node(&env);
        let _ = env.connect_with_audio_node(bus);
        let _ = osc.start_with_when(t);
        let _ = osc.stop_with_when(t + 0.26);
    }

    fn trigger_snare(&self, t: f64) {
        let (Some(ctx), Some(bus)) = (&self.ctx, &self.stem_gains[0]) else {
            return;
        };
        // Noise snap
        if let (Some(nbuf), Ok(src), Ok(filt), Ok(env)) = (
            &self.noise_buf,
            ctx.create_buffer_source(),
            ctx.create_biquad_filter(),
            ctx.create_gain(),
        ) {
            src.set_buffer(Some(nbuf));
            filt.set_type(BiquadFilterType::Bandpass);
            let _ = filt.frequency().set_value_at_time(1850.0, t);
            let _ = filt.q().set_value_at_time(0.9, t);

            let _ = env.gain().set_value_at_time(0.42, t);
            let _ = env.gain().exponential_ramp_to_value_at_time(0.001, t + 0.15);

            let _ = src.connect_with_audio_node(&filt);
            let _ = filt.connect_with_audio_node(&env);
            let _ = env.connect_with_audio_node(bus);
            let _ = src.start_with_when_and_grain_offset_and_grain_duration(t, 0.0, 0.17);
        }
        // Tonal body
        if let (Ok(osc), Ok(env)) = (ctx.create_oscillator(), ctx.create_gain()) {
            osc.set_type(OscillatorType::Triangle);
            let _ = osc.frequency().set_value_at_time(210.0, t);
            let _ = osc.frequency().exponential_ramp_to_value_at_time(125.0, t + 0.08);
            let _ = env.gain().set_value_at_time(0.32, t);
            let _ = env.gain().exponential_ramp_to_value_at_time(0.001, t + 0.11);
            let _ = osc.connect_with_audio_node(&env);
            let _ = env.connect_with_audio_node(bus);
            let _ = osc.start_with_when(t);
            let _ = osc.stop_with_when(t + 0.12);
        }
    }

    fn trigger_hat(&self, t: f64, vel: f32) {
        let (Some(ctx), Some(bus), Some(nbuf)) = (&self.ctx, &self.stem_gains[0], &self.noise_buf)
        else {
            return;
        };
        let (Ok(src), Ok(filt), Ok(env)) = (
            ctx.create_buffer_source(),
            ctx.create_biquad_filter(),
            ctx.create_gain(),
        ) else {
            return;
        };
        src.set_buffer(Some(nbuf));
        filt.set_type(BiquadFilterType::Highpass);
        let _ = filt.frequency().set_value_at_time(7600.0, t);
        let _ = env.gain().set_value_at_time(vel, t);
        let _ = env.gain().exponential_ramp_to_value_at_time(0.001, t + 0.055);
        let _ = src.connect_with_audio_node(&filt);
        let _ = filt.connect_with_audio_node(&env);
        let _ = env.connect_with_audio_node(bus);
        let _ = src.start_with_when_and_grain_offset_and_grain_duration(t, 0.0, 0.065);
    }

    fn trigger_bass(&self, t: f64, freq: f32, dur: f64) {
        let (Some(ctx), Some(bus)) = (&self.ctx, &self.stem_gains[1]) else {
            return;
        };
        let (Ok(osc), Ok(filt), Ok(env)) = (
            ctx.create_oscillator(),
            ctx.create_biquad_filter(),
            ctx.create_gain(),
        ) else {
            return;
        };
        osc.set_type(OscillatorType::Sawtooth);
        let _ = osc.frequency().set_value_at_time(freq, t);

        filt.set_type(BiquadFilterType::Lowpass);
        let _ = filt.q().set_value_at_time(4.2, t);
        let _ = filt.frequency().set_value_at_time(980.0, t);
        let _ = filt.frequency().exponential_ramp_to_value_at_time(175.0, t + dur);

        let _ = env.gain().set_value_at_time(0.001, t);
        let _ = env.gain().linear_ramp_to_value_at_time(0.38, t + 0.008);
        let _ = env.gain().exponential_ramp_to_value_at_time(0.001, t + dur);

        let _ = osc.connect_with_audio_node(&filt);
        let _ = filt.connect_with_audio_node(&env);
        let _ = env.connect_with_audio_node(bus);
        let _ = osc.start_with_when(t);
        let _ = osc.stop_with_when(t + dur + 0.02);
    }

    fn trigger_lead(&self, t: f64, freq: f32, dur: f64) {
        let (Some(ctx), Some(bus)) = (&self.ctx, &self.stem_gains[2]) else {
            return;
        };
        let (Ok(osc1), Ok(osc2), Ok(filt), Ok(env)) = (
            ctx.create_oscillator(),
            ctx.create_oscillator(),
            ctx.create_biquad_filter(),
            ctx.create_gain(),
        ) else {
            return;
        };
        osc1.set_type(OscillatorType::Triangle);
        osc2.set_type(OscillatorType::Sawtooth);
        let _ = osc1.frequency().set_value_at_time(freq, t);
        let _ = osc2.frequency().set_value_at_time(freq * 1.004, t);

        filt.set_type(BiquadFilterType::Lowpass);
        let _ = filt.frequency().set_value_at_time(3200.0, t);
        let _ = filt.frequency().exponential_ramp_to_value_at_time(900.0, t + dur);

        let _ = env.gain().set_value_at_time(0.001, t);
        let _ = env.gain().linear_ramp_to_value_at_time(0.16, t + 0.012);
        let _ = env.gain().exponential_ramp_to_value_at_time(0.001, t + dur);

        let _ = osc1.connect_with_audio_node(&filt);
        let _ = osc2.connect_with_audio_node(&filt);
        let _ = filt.connect_with_audio_node(&env);
        let _ = env.connect_with_audio_node(bus);
        let _ = osc1.start_with_when(t);
        let _ = osc2.start_with_when(t);
        let _ = osc1.stop_with_when(t + dur + 0.03);
        let _ = osc2.stop_with_when(t + dur + 0.03);
    }

    fn trigger_pad_chord(&self, t: f64, freqs: [f32; 3], dur: f64) {
        let (Some(ctx), Some(bus)) = (&self.ctx, &self.stem_gains[3]) else {
            return;
        };
        let (Ok(filt), Ok(env)) = (ctx.create_biquad_filter(), ctx.create_gain()) else {
            return;
        };
        filt.set_type(BiquadFilterType::Lowpass);
        let _ = filt.frequency().set_value_at_time(820.0, t);
        let _ = filt.frequency().linear_ramp_to_value_at_time(1450.0, t + dur * 0.45);
        let _ = filt.frequency().linear_ramp_to_value_at_time(680.0, t + dur);

        let _ = env.gain().set_value_at_time(0.001, t);
        let _ = env.gain().linear_ramp_to_value_at_time(0.11, t + 0.35);
        let _ = env.gain().set_value_at_time(0.10, t + (dur - 0.35).max(0.4));
        let _ = env.gain().exponential_ramp_to_value_at_time(0.001, t + dur);

        let _ = filt.connect_with_audio_node(&env);
        let _ = env.connect_with_audio_node(bus);

        for f in freqs {
            if let Ok(osc) = ctx.create_oscillator() {
                osc.set_type(OscillatorType::Sawtooth);
                let _ = osc.frequency().set_value_at_time(f * 0.5, t);
                let _ = osc.connect_with_audio_node(&filt);
                let _ = osc.start_with_when(t);
                let _ = osc.stop_with_when(t + dur + 0.05);
            }
        }
    }

    fn trigger_vox_chop(&self, t: f64, freq: f32, vowel: usize, dur: f64) {
        let (Some(ctx), Some(bus)) = (&self.ctx, &self.stem_gains[4]) else {
            return;
        };
        let (Ok(osc), Ok(f1), Ok(f2), Ok(env)) = (
            ctx.create_oscillator(),
            ctx.create_biquad_filter(),
            ctx.create_biquad_filter(),
            ctx.create_gain(),
        ) else {
            return;
        };
        osc.set_type(OscillatorType::Sawtooth);
        let _ = osc.frequency().set_value_at_time(freq * 0.5, t);

        // Two vocal formant bandpass resonators ("ah" vs "oo")
        let (form1, form2) = if vowel == 0 {
            (720.0, 1280.0)
        } else {
            (420.0, 920.0)
        };
        f1.set_type(BiquadFilterType::Bandpass);
        let _ = f1.frequency().set_value_at_time(form1, t);
        let _ = f1.q().set_value_at_time(5.5, t);

        f2.set_type(BiquadFilterType::Bandpass);
        let _ = f2.frequency().set_value_at_time(form2, t);
        let _ = f2.q().set_value_at_time(6.5, t);

        let _ = env.gain().set_value_at_time(0.001, t);
        let _ = env.gain().linear_ramp_to_value_at_time(0.24, t + 0.025);
        let _ = env.gain().exponential_ramp_to_value_at_time(0.001, t + dur);

        let _ = osc.connect_with_audio_node(&f1);
        let _ = osc.connect_with_audio_node(&f2);
        let _ = f1.connect_with_audio_node(&env);
        let _ = f2.connect_with_audio_node(&env);
        let _ = env.connect_with_audio_node(bus);
        let _ = osc.start_with_when(t);
        let _ = osc.stop_with_when(t + dur + 0.04);
    }
}
