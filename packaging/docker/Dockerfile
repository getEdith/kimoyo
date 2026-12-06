FROM gcr.io/distroless/static-debian12
ARG TARGETARCH
ENV KIMOYO_IMAGE=ghcr.io/pulkitxm/kimoyo
COPY linux-${TARGETARCH}/kimoyo /usr/local/bin/kimoyo
WORKDIR /work
ENTRYPOINT ["/usr/local/bin/kimoyo"]
