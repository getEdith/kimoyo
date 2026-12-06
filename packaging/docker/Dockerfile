FROM gcr.io/distroless/static-debian12
ARG TARGETARCH
COPY linux-${TARGETARCH}/kimoyo /usr/local/bin/kimoyo
WORKDIR /work
ENTRYPOINT ["/usr/local/bin/kimoyo"]
