FROM postgres:17-alpine

COPY infrastructure/backup/run-backups.sh /usr/local/bin/run-backups
RUN chmod 0755 /usr/local/bin/run-backups

ENTRYPOINT ["/usr/local/bin/run-backups"]
