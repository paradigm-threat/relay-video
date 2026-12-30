/**
 * Unit tests for spoken errors + container/codec helpers.
 * Run: node --test apps/web/src/playback-support.test.mjs
 */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  PlaybackErrorCode,
  makePlaybackError,
  spokenMessageForError,
  containerHintFromUrl,
  nativeLikelySupports,
  videoDecoderConfig,
  audioDecoderConfig,
  formatBytesSpoken,
  MAX_IN_MEMORY_DEMUX_BYTES,
} from './playback-support.js';

test('containerHintFromUrl classifies matroska / mp4 / webm', () => {
  assert.equal(containerHintFromUrl('a/b/c.mkv'), 'matroska');
  assert.equal(containerHintFromUrl('x.MKV?token=1'), 'matroska');
  assert.equal(containerHintFromUrl('clip.mp4'), 'mp4');
  assert.equal(containerHintFromUrl('v.webm'), 'webm');
  assert.equal(containerHintFromUrl('noext'), 'unknown');
});

test('nativeLikelySupports never claims Matroska', () => {
  assert.equal(nativeLikelySupports('master.mkv'), false);
  const fake = {
    canPlayType(s) {
      return s.includes('avc1') ? 'probably' : '';
    },
  };
  assert.equal(nativeLikelySupports('a.mp4', fake), true);
  assert.equal(nativeLikelySupports('a.mkv', fake), false);
});

test('makePlaybackError carries code + spoken userMessage', () => {
  const err = makePlaybackError(PlaybackErrorCode.WEBCODECS_UNSUPPORTED, 'hvc1 rejected');
  assert.equal(err.code, 'WEBCODECS_UNSUPPORTED');
  assert.match(err.userMessage, /hardware decode/i);
  assert.match(err.message, /hardware decode/i);
  assert.match(err.message, /hvc1 rejected/);
});

test('spokenMessageForError prefers userMessage and maps codes', () => {
  assert.match(
    spokenMessageForError(makePlaybackError(PlaybackErrorCode.SOURCE_TOO_LARGE)),
    /large file|1080p/i,
  );
  assert.match(
    spokenMessageForError({ code: 'FETCH_FAILED', message: 'HTTP 404' }),
    /could not be downloaded/i,
  );
  assert.match(
    spokenMessageForError(new Error('VideoDecoder rejects hvc1')),
    /hardware decode/i,
  );
  assert.match(spokenMessageForError(null), /Playback failed/i);
});

test('videoDecoderConfig builds avc1 from avcC', () => {
  // version=1 profile=0x42 compat=0xc0 level=0x1e
  const avcC = Uint8Array.from([1, 0x42, 0xc0, 0x1e, 0xff]);
  const b64 = Buffer.from(avcC).toString('base64');
  const cfg = videoDecoderConfig({
    codec_id: 'V_MPEG4/ISO/AVC',
    codec_private_b64: b64,
    width: 640,
    height: 360,
  });
  assert.ok(cfg);
  assert.equal(cfg.codec, 'avc1.42C01E');
  assert.equal(cfg.codedWidth, 640);
  assert.ok(cfg.description);
});

test('videoDecoderConfig maps HEVC and rejects unknown', () => {
  const hevc = videoDecoderConfig({
    codec_id: 'V_MPEGH/ISO/HEVC',
    width: 1920,
    height: 1080,
  });
  assert.ok(hevc);
  assert.match(hevc.codec, /^hvc1\./);
  assert.equal(videoDecoderConfig({ codec_id: 'V_UNSEEN' }), null);
  assert.equal(videoDecoderConfig(null), null);
});

test('audioDecoderConfig AAC / Opus', () => {
  const aac = audioDecoderConfig({
    codec_id: 'A_AAC',
    sample_rate: 48000,
    channels: 2,
    codec_private_b64: 'EZBW5QA=',
  });
  assert.equal(aac.codec, 'mp4a.40.2');
  assert.equal(aac.sampleRate, 48000);
  const opus = audioDecoderConfig({ codec_id: 'A_OPUS', sample_rate: 48000, channels: 2 });
  assert.equal(opus.codec, 'opus');
  assert.equal(audioDecoderConfig({ codec_id: 'A_AC3' }), null);
});

test('formatBytesSpoken and size gate constant', () => {
  assert.equal(formatBytesSpoken(500), '500 B');
  assert.match(formatBytesSpoken(12 * 1024), /KB/);
  assert.match(formatBytesSpoken(3 * 1024 * 1024), /MB/);
  assert.ok(MAX_IN_MEMORY_DEMUX_BYTES >= 64 * 1024 * 1024);
});

test('parseTotalSizeFromHeaders prefers Content-Range total', async () => {
  const { parseTotalSizeFromHeaders, probeSourceByteLength } = await import('./playback-support.js');
  const headers = {
    get(name) {
      const n = String(name).toLowerCase();
      if (n === 'content-range') return 'bytes 0-0/1646149165';
      if (n === 'content-length') return '1';
      return null;
    },
  };
  assert.equal(parseTotalSizeFromHeaders(headers), 1646149165);
  const fetchImpl = async () => ({
    ok: true,
    status: 206,
    headers,
    body: { cancel() {} },
  });
  const n = await probeSourceByteLength('https://example/x.mkv', fetchImpl);
  assert.equal(n, 1646149165);
});
