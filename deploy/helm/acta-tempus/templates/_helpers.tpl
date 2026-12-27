{{- define "acta.fullname" -}}
{{- printf "%s" .Release.Name | trunc 63 | trimSuffix "-" -}}
{{- end -}}

{{- define "acta.labels" -}}
app.kubernetes.io/name: acta-tempus
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
{{- end -}}

{{- define "acta.selector" -}}
app.kubernetes.io/name: acta-tempus
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/component: {{ .component }}
{{- end -}}

{{- define "acta.image" -}}
{{ .Values.image.repository }}:{{ .Values.image.tag | default .Chart.AppVersion }}
{{- end -}}

{{/* Bundled PostgreSQL password: from values, else kept from the existing Secret, else generated once. */}}
{{- define "acta.pgPassword" -}}
{{- if .Values.postgresql.password -}}
{{- .Values.postgresql.password -}}
{{- else -}}
{{- $existing := lookup "v1" "Secret" .Release.Namespace (printf "%s-secrets" (include "acta.fullname" .)) -}}
{{- if and $existing (index $existing.data "POSTGRES_PASSWORD") -}}
{{- index $existing.data "POSTGRES_PASSWORD" | b64dec -}}
{{- else -}}
{{- randAlphaNum 32 -}}
{{- end -}}
{{- end -}}
{{- end -}}

{{/* Environment of the app and migrate containers. */}}
{{- define "acta.appEnv" -}}
envFrom:
  - configMapRef:
      name: {{ include "acta.fullname" . }}-config
  - secretRef:
      name: {{ include "acta.fullname" . }}-secrets
{{- if or .Values.database.existingSecret (and (eq .Values.storage.driver "s3") .Values.storage.s3.existingSecret) .Values.agentReports.postgate.existingSecret .Values.mail.existingSecret .Values.signIn.existingSecret }}
env:
  {{- with .Values.database.existingSecret }}
  - name: DATABASE_URL
    valueFrom: { secretKeyRef: { name: {{ . }}, key: DATABASE_URL } }
  {{- end }}
  {{- if and (eq .Values.storage.driver "s3") .Values.storage.s3.existingSecret }}
  - name: S3_ACCESS_KEY_ID
    valueFrom: { secretKeyRef: { name: {{ .Values.storage.s3.existingSecret }}, key: S3_ACCESS_KEY_ID } }
  - name: S3_SECRET_ACCESS_KEY
    valueFrom: { secretKeyRef: { name: {{ .Values.storage.s3.existingSecret }}, key: S3_SECRET_ACCESS_KEY } }
  {{- end }}
  {{- with .Values.agentReports.postgate.existingSecret }}
  - name: POSTGATE_KEY
    valueFrom: { secretKeyRef: { name: {{ . }}, key: POSTGATE_KEY } }
  {{- end }}
  {{- with .Values.mail.existingSecret }}
  - name: SMTP_PASSWORD
    valueFrom: { secretKeyRef: { name: {{ . }}, key: SMTP_PASSWORD } }
  {{- end }}
  {{- with .Values.signIn.existingSecret }}
  - name: OIDC_CLIENT_SECRET
    valueFrom: { secretKeyRef: { name: {{ . }}, key: OIDC_CLIENT_SECRET } }
  {{- end }}
{{- end }}
{{- end }}
