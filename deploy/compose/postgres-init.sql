-- Runs once when the dev volume is created: separate databases for e2e runs
-- and for the local two-container cluster.
CREATE DATABASE acta_tempus_e2e;
CREATE DATABASE acta_tempus_cluster;
