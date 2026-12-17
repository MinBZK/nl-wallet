#!/usr/bin/env bash
# Generates a certificate chain and CRLs signed with Brainpool keys, as test fixtures for chain and CRL verification:
#
# - root.pem:          self-signed brainpoolP384r1 CA, signed with ecdsa-with-SHA384
# - intermediate.pem:  brainpoolP256r1 CA, signed by the root with ecdsa-with-SHA384
# - leaf.pem:          P-256 end-entity certificate, signed by the intermediate with ecdsa-with-SHA256
# - leaf_revoked.pem:  like leaf.pem, but revoked
# - root.crl:          empty CRL of the root, signed with ecdsa-with-SHA384
# - intermediate.crl:  CRL of the intermediate revoking leaf_revoked.pem, signed with ecdsa-with-SHA256
#
# rcgen cannot generate Brainpool keys, hence OpenSSL. The private keys are discarded.

set -euo pipefail

out_dir="$(cd -- "$( dirname -- "${BASH_SOURCE[0]}" )" &> /dev/null && pwd -P)"
work_dir="$(mktemp -d)"
trap 'rm -rf "$work_dir"' EXIT
cd "$work_dir"

days=36500

cat > ext.cnf <<'EOF'
[root]
basicConstraints = critical, CA:true
keyUsage = critical, keyCertSign, cRLSign
subjectKeyIdentifier = hash

[intermediate]
basicConstraints = critical, CA:true, pathlen:0
keyUsage = critical, keyCertSign, cRLSign
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid

[leaf]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid
EOF

# Minimal configuration for `openssl ca`, which is needed to revoke certificates and generate CRLs.
ca_config() {
    local name="$1" digest="$2"
    mkdir -p "$name"
    : > "$name/index.txt"
    echo 01 > "$name/crlnumber"
    cat > "$name/ca.cnf" <<EOF
[ca]
default_ca = ca

[ca]
database = $name/index.txt
crlnumber = $name/crlnumber
certificate = $name.pem
private_key = $name.key
default_md = $digest
default_crl_days = $days
crl_extensions = crl_ext

[crl_ext]
authorityKeyIdentifier = keyid
EOF
}

gen_key() {
    openssl genpkey -algorithm EC -pkeyopt "ec_paramgen_curve:$2" -pkeyopt ec_param_enc:named_curve -out "$1.key"
}

# Issue a certificate for key $1 with subject CN $2, signed by CA $3 with digest $4 and extensions section $5.
issue() {
    openssl req -new -key "$1.key" -subj "/CN=$2" -out "$1.csr"
    openssl x509 -req -in "$1.csr" -CA "$3.pem" -CAkey "$3.key" -"$4" -days "$days" \
        -extfile ext.cnf -extensions "$5" -set_serial "0x$(openssl rand -hex 16)" -out "$1.pem"
}

gen_key root brainpoolP384r1
openssl req -new -key root.key -subj "/CN=Brainpool test root" -out root.csr
openssl x509 -req -in root.csr -key root.key -sha384 -days "$days" -extfile ext.cnf -extensions root \
    -set_serial "0x$(openssl rand -hex 16)" -out root.pem

gen_key intermediate brainpoolP256r1
issue intermediate "Brainpool test intermediate" root sha384 intermediate

gen_key leaf prime256v1
issue leaf "Brainpool test leaf" intermediate sha256 leaf

gen_key leaf_revoked prime256v1
issue leaf_revoked "Brainpool test revoked leaf" intermediate sha256 leaf

ca_config root sha384
openssl ca -config root/ca.cnf -gencrl -out root.crl.pem

ca_config intermediate sha256
openssl ca -config intermediate/ca.cnf -revoke leaf_revoked.pem -crl_reason keyCompromise
openssl ca -config intermediate/ca.cnf -gencrl -out intermediate.crl.pem

cp root.pem intermediate.pem leaf.pem leaf_revoked.pem "$out_dir/"
openssl crl -in root.crl.pem -outform DER -out "$out_dir/root.crl"
openssl crl -in intermediate.crl.pem -outform DER -out "$out_dir/intermediate.crl"
