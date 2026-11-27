# RDS public trust roots

`rds-global-bundle.pem` is the public Amazon RDS trust bundle downloaded on 2026-11-27 from <https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem>. It contains public CA certificates, not private credentials. The AWS Pulumi adapter points `MDT_PG_CA` at this bundle; the PostgreSQL client validates certificate chains and hostnames.

Refresh it from that official source as part of normal image maintenance and test against a staging RDS instance before changing production. Other providers can mount their CA bundle at any path and set the same environment variable.
90a6f1a7978a1b1b096dca6c57511ca48d3b8cf052f8e704baf358f34ea2f21b  deploy/certs/rds-global-bundle.pem
