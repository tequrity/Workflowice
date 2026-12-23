# Runtime for the test binary of the app library (it links GTK): see lan.sh.
FROM debian:13
RUN apt-get update && apt-get install -y --no-install-recommends libgtk-3-0t64 && rm -rf /var/lib/apt/lists/*
