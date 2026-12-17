qcelp decoder plan (clean-room: c.s0020-a text only, never c.r0020; black-box against ffmpeg)

spec text: cs0020a.txt (kimoyo pdf-to-text of the arib c.s0020-a v1.0 pdf)
decoder sections:
- table 2.4.1-1 / 2.4.1-2: parameters and bit allocations per rate
- 2.4.7.1-2.4.7.4: packing per rate (1, 1/2, 1/4, 1/8)
- 2.4.3.3.1-2.4.3.3.6: lsp codes -> lsp, 1/8 stability, low-pass, interpolation, lsp -> lpc, bandwidth expansion
- 2.4.5.2: pitch decoding
- 2.4.6.2.1-2.4.6.2.3: codebook decoding per rate
- 2.4.8.1-2.4.8.4: scaled codebook vector, pitch synthesis, pitch pre-filter, formant synthesis
- 2.4.8.6: adaptive postfilter
- 2.4.8.7: erasure, blank, incorrect packets
- 2.4.9: initialization; 2.4.11.2: decoding summary
containers: qcp (rfc 3625), 3gp/3g2 sample entry 'sqcp', mp4 'mp4a' with oti 0xe1
test material: samples.ffmpeg.org A-codecs/qclp (check), 3g2 phone clips
patents: sweep recorded 2026-12-17 (core families expired 2012-2015); recheck uspto before shipping

black-box findings vs ffmpeg 9.1 (2026-12-17), prototype in proto/, fit scripts in fit/:
- output float = value / 8192
- lsp vq tables used unrounded (no 2^-14 quantisation); lsp->lpc in double
- vq3 index 0 x is 0.0225 in ffmpeg (spec text says 0.0255); every other vq entry matches
- formant filter: per-40 subframe interpolated lpc (0.25/0.5/0.75/1), bw expansion 0.9883
- postfilter: whole frame with current (uninterpolated) lpc, zeros 0.625, poles 0.775, tilt fir 1 - 0.3 z^-1, gain target sqrt(Ein/Eout) over 160 samples, smoothed per sample g = 0.9375 g + 0.0625 target, g starts at 0
- erasure: fixed full-rate codebook index 44, sign +, continuous n 0..159; gain db = base - {0,1,2,6} (base = last decoded db, not cumulative); G' prev not updated during erasures; 4x40 interpolation; gains of an lsp-rejected packet are still decoded into history first
- leading explicit erasure (octet 14) gives no output in ffmpeg
- status: qcpclip 112 dB (all full), for474 77 dB 4 bad frames; rate 1/8 and erasure-in-speech paths still mismatched (0036580847 0.23 dB)

state at pause (2026-12-17, paused for the v0.6.53 rotate fix and the wrap-up):
- this folder is research only and is not part of the kimoyo build; proto/ is a standalone crate (`cargo build --release` in proto/)
- not committed: the spec pdf and its text (download the public c.s0020-a pdf and convert it with kimoyo pdf-to-text), the sample files (samples.ffmpeg.org A-codecs/qclp and A-codecs/qcp, names in samples/*.list), ffmpeg f32 references (regenerate with `ffmpeg -i X -c:a pcm_f32le -f f32le X.f32`)
- probe/*.txt are craft specs: `qproto craft spec.txt out.qcp`, then `qproto out.qcp ref.f32` prints snr against ffmpeg
- next: fix rate 1/8 decoding (noise seed, lsp 1/8 stability path) and erasure inside speech until 0036580847 matches; then port into kimoyo: qcp riff 'QLCM' demux, 3gp 'sqcp', mp4a oti 0xe1, mov 'Qclp'; recheck uspto patents before shipping
