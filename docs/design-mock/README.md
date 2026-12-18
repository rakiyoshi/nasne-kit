# Frontend design preview

Open `index.html` directly in Chrome. No installation, build, server, network, API settings, or credentials are required. To share it, zip this directory; the recipient can extract it and open `index.html`.

The prototype covers Overview, Library, Program guide, Reservations, and Devices. Try searching and filtering recordings, viewing recording details, changing guide dates, and adding a sample reservation from a program. Browser Back/Forward navigates between screens. The layout adapts to desktop and mobile widths.

All programs, connection states, reservations, and capacities are fictional. Changes live only in the current tab and reset on reload. Recording playback and real device operations are not implemented. Library, guide, and reservation screens explore future features, not existing API capabilities. Existing application files are unchanged.

The interface uses a blue theme and text-based recording lists. Thumbnail retrieval is unverified and is not assumed by this design. The public [node-nasne API notes](https://github.com/naokiy/node-nasne) list a possible thumbnail endpoint with its format and availability unconfirmed (reviewed 2026-12-18); this project has no thumbnail implementation or hardware verification.

Review the information hierarchy, colors, density, navigation, and mobile layout before choosing a production implementation. This single file is a disposable design artifact, not a proposed application architecture.
