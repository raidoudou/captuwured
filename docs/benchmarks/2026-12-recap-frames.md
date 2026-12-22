# How fast frames travel from the page to the app

Measured on 2026-12-22 on the user's PC, debug build of the app, isolated
folders, no game running. 400 frames of 1280 × 720, each one made of a JPEG of
the size of an extract decoded then drawn, a text and 20 shapes, turned into a
JPEG at quality 0.92 by an `OffscreenCanvas`, and sent by `invoke` as a raw body;
two sendings at most at the same time. Writing them to the disk is not counted.

| Window | Total | Drawing | JPEG | Sending | Frame |
|---|---|---|---|---|---|
| shown | 6.7 s | 4.2 ms | 12.1 ms | 7.0 ms | 204 KB |
| minimised | 6.2 s | 4.1 ms | 10.9 ms | 6.8 ms | 204 KB |

The limit to go on was 15 s. Decision: 30 images a second, quality 0.92. A
minimised window does not slow it down.