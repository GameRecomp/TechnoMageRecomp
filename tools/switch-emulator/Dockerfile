# SPDX-License-Identifier: MIT
# The Nintendo Switch emulator for trying the Switch package (tools/switch-emulator/run): Ryubing
# 1.4.0 (a maintained Ryujinx), pinned by SHA-256, on Debian with Xvfb, xdotool, ImageMagick and
# Mesa's software Vulkan (lavapipe). It runs homebrew without Nintendo's keys or firmware; never
# give it either.
FROM debian:trixie-slim
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    xvfb xdotool imagemagick x11-apps mesa-vulkan-drivers libgl1-mesa-dri libegl1 libgl1 \
    libvulkan1 libicu76 libfontconfig1 libx11-6 libxcursor1 libxrandr2 libxi6 libsm6 libice6 \
    libjack-jackd2-0 libasound2t64 libpulse0 libudev1 libdbus-1-3 ca-certificates curl procps \
    && rm -rf /var/lib/apt/lists/*
RUN curl -fsSL -o /tmp/ryujinx.tar.gz \
      https://git.ryujinx.app/ryubing/ryujinx/releases/download/1.4.0/ryujinx-1.4.0-linux_x64.tar.gz \
    && echo "a1fba9f2036af5bb8550b92b8aeaf3e5aba3ff5cdab9438bc64236a19307eeb9  /tmp/ryujinx.tar.gz" \
      | sha256sum -c --quiet \
    && mkdir /opt/ryujinx && tar -xzf /tmp/ryujinx.tar.gz -C /opt/ryujinx && rm /tmp/ryujinx.tar.gz
