# Assemble the same Linux executable as the archive. See docs/dashboard.md.
FROM ubuntu:24.04
COPY target/release/ophi /usr/local/bin/ophi
COPY LICENSE packages/dashboard/NOTICE /usr/share/doc/ophi/
USER 65532:65532
EXPOSE 8787
ENTRYPOINT ["/usr/local/bin/ophi"]
CMD ["--db", "/data/history.db", "dashboard", "--container"]
