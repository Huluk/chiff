# Voice knobs: fit folder (study branch, never merged)

Analysis by synthesis of chiff's voice knobs. The probe (crates/chiff/src/instrument/voice/
probe.rs and the voice_serve example) exposes the voice's fixed constants and pitch rules
as values a run can change; with its defaults it renders exactly as main. The example
renders a note and measures its distance to a recording in one request.

Data: features of 249 VocalSet long tones (CC BY 4.0, Wilkins et al. 2018), 14 train and
3 validation singers; no audio. Fitted values stay on this branch and are not used in
chiff (CLAUDE.md: no per-singer sets of real singers).

Needs Rust and Python 3 (numpy, scipy; run.sh makes a venv).

    voice-knobs/run.sh scheme S1     # personal knobs per sample, the rest per sex (+ pitch slope)
    voice-knobs/run.sh scheme S1k    # S1 with chiff's shipped pitch rules
    voice-knobs/run.sh scheme S2     # personal knobs one per singer, slide per note
    voice-knobs/run.sh scheme Snone4 # nothing personal
    voice-knobs/run.sh apply S1      # S1's shared values on the validation singers

Results: fits-NAME.jsonl, NAME-theta.json, NAME.log. All runs resume after interruption.
